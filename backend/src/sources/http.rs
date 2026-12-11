//! HTTP client with conditional-request caching (ETag / Last-Modified) so
//! that periodic checks stay within public API rate limits.

use std::time::Duration;

use anyhow::{Context, bail};
use reqwest::StatusCode;
use reqwest::header::{ETAG, HeaderMap, HeaderValue, IF_MODIFIED_SINCE, IF_NONE_MATCH, LAST_MODIFIED};
use serde_json::Value;
use sqlx::Row;

use crate::core::time;
use crate::database::Db;

#[derive(Clone)]
pub struct HttpClient {
    client: reqwest::Client,
    db: Db,
    github_token: Option<String>,
}

#[derive(Debug)]
pub enum Fetched {
    /// Body plus whether it came from the local cache (304).
    Ok {
        body: String,
        cached: bool,
    },
    NotFound,
}

impl HttpClient {
    pub fn new(db: Db, github_token: Option<String>) -> anyhow::Result<Self> {
        let client = reqwest::Client::builder()
            .user_agent(concat!("GinHub/", env!("CARGO_PKG_VERSION"), " (+https://github.com/lucasrbsouza/ginhub)"))
            .timeout(Duration::from_secs(30))
            .connect_timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::limited(5))
            .build()?;
        Ok(HttpClient { client, db, github_token })
    }

    pub fn raw(&self) -> &reqwest::Client {
        &self.client
    }

    fn extra_headers(&self, url: &str) -> HeaderMap {
        let mut h = HeaderMap::new();
        if url.starts_with("https://api.github.com/") {
            h.insert("Accept", HeaderValue::from_static("application/vnd.github+json"));
            h.insert("X-GitHub-Api-Version", HeaderValue::from_static("2022-11-28"));
            if let Some(token) = &self.github_token
                && let Ok(v) = HeaderValue::from_str(&format!("Bearer {token}"))
            {
                h.insert("Authorization", v);
            }
        }
        h
    }

    /// GET with conditional caching. 404/410 map to `NotFound`.
    pub async fn get_text(&self, url: &str) -> anyhow::Result<Fetched> {
        let cached =
            sqlx::query("SELECT etag, last_modified, body FROM http_cache WHERE url = ?").bind(url).fetch_optional(&self.db).await?;
        let mut req = self.client.get(url).headers(self.extra_headers(url));
        if let Some(row) = &cached {
            if let Some(etag) = row.get::<Option<String>, _>(0) {
                req = req.header(IF_NONE_MATCH, etag);
            } else if let Some(lm) = row.get::<Option<String>, _>(1) {
                req = req.header(IF_MODIFIED_SINCE, lm);
            }
        }
        let resp = req.send().await.with_context(|| format!("request to {url} failed"))?;
        let status = resp.status();
        if status == StatusCode::NOT_MODIFIED
            && let Some(row) = cached
            && let Some(body) = row.get::<Option<String>, _>(2)
        {
            return Ok(Fetched::Ok { body, cached: true });
        }
        if status == StatusCode::NOT_FOUND || status == StatusCode::GONE {
            return Ok(Fetched::NotFound);
        }
        if status == StatusCode::FORBIDDEN || status == StatusCode::TOO_MANY_REQUESTS {
            let remaining = resp.headers().get("x-ratelimit-remaining").and_then(|v| v.to_str().ok()).map(String::from);
            let reset = resp.headers().get("x-ratelimit-reset").and_then(|v| v.to_str().ok()).map(String::from);
            if remaining.as_deref() == Some("0") || status == StatusCode::TOO_MANY_REQUESTS {
                let when = reset
                    .and_then(|r| r.parse::<i64>().ok())
                    .and_then(|ts| chrono::DateTime::from_timestamp(ts, 0))
                    .map(time::to_str)
                    .unwrap_or_else(|| "later".into());
                bail!("rate limited by {} until {when} (set GITHUB_TOKEN to raise the limit)", host_of(url));
            }
        }
        if !status.is_success() {
            bail!("{} returned HTTP {}", host_of(url), status.as_u16());
        }
        let etag = resp.headers().get(ETAG).and_then(|v| v.to_str().ok()).map(String::from);
        let last_modified = resp.headers().get(LAST_MODIFIED).and_then(|v| v.to_str().ok()).map(String::from);
        let body = resp.text().await?;
        if etag.is_some() || last_modified.is_some() {
            sqlx::query(
                "INSERT INTO http_cache (url, etag, last_modified, body, status, fetched_at) VALUES (?, ?, ?, ?, ?, ?)
                 ON CONFLICT(url) DO UPDATE SET etag = excluded.etag, last_modified = excluded.last_modified,
                   body = excluded.body, status = excluded.status, fetched_at = excluded.fetched_at",
            )
            .bind(url)
            .bind(etag)
            .bind(last_modified)
            .bind(&body)
            .bind(status.as_u16() as i64)
            .bind(time::now_str())
            .execute(&self.db)
            .await?;
        }
        Ok(Fetched::Ok { body, cached: false })
    }

    pub async fn get_json(&self, url: &str) -> anyhow::Result<Option<Value>> {
        match self.get_text(url).await? {
            Fetched::Ok { body, .. } => Ok(Some(serde_json::from_str(&body).with_context(|| format!("invalid JSON from {url}"))?)),
            Fetched::NotFound => Ok(None),
        }
    }

    /// GET returning raw bytes (no caching), used for compressed metadata.
    pub async fn get_bytes(&self, url: &str) -> anyhow::Result<Vec<u8>> {
        let resp = self.client.get(url).send().await?;
        if !resp.status().is_success() {
            bail!("{} returned HTTP {}", host_of(url), resp.status().as_u16());
        }
        Ok(resp.bytes().await?.to_vec())
    }
}

pub fn host_of(url: &str) -> String {
    url::Url::parse(url).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_else(|| url.to_string())
}
