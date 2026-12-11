<script lang="ts">
  import { Sun, Moon, Monitor, Play, Moon as MoonIcon, X, Plus } from '@lucide/svelte';
  import { onMount, tick } from 'svelte';
  import { api } from '../lib/api/client';
  import type {
    Category,
    HubSettings,
    Integration,
    Job,
    NotificationPrefs,
    Paged,
    Priority,
    RunnerStatus,
    ToolId,
    WorkerStatus,
  } from '../lib/api/types';
  import { CATEGORIES, PRIORITIES, TOOL_IDS } from '../lib/api/types';
  import PageHeader from '../layouts/PageHeader.svelte';
  import Panel from '../lib/ds/Panel.svelte';
  import Segmented from '../lib/ds/Segmented.svelte';
  import Switch from '../lib/ds/Switch.svelte';
  import Select from '../lib/ds/Select.svelte';
  import Input from '../lib/ds/Input.svelte';
  import Field from '../lib/ds/Field.svelte';
  import Button from '../lib/ds/Button.svelte';
  import IconButton from '../lib/ds/IconButton.svelte';
  import Badge from '../lib/ds/Badge.svelte';
  import Callout from '../lib/ds/Callout.svelte';
  import Skeleton from '../lib/ds/Skeleton.svelte';
  import ErrorState from '../lib/ds/ErrorState.svelte';
  import ToolChip from '../lib/components/ToolChip.svelte';
  import DateValue from '../lib/components/DateValue.svelte';
  import PathText from '../lib/components/PathText.svelte';
  import PushDevices from '../lib/components/PushDevices.svelte';
  import RunnerHint from '../lib/components/RunnerHint.svelte';
  import { Resource } from '../lib/utils/resource.svelte';
  import { theme, type ThemePref } from '../lib/state/theme.svelte';
  import { app } from '../lib/state/app.svelte';
  import { live } from '../lib/state/live.svelte';
  import { toasts } from '../lib/state/toasts.svelte';
  import { i18n, LOCALES, t, type Locale } from '../lib/i18n/index.svelte';
  import { errorMessage } from '../lib/utils/errors';
  import { debounce } from '../lib/utils/format';

  const sections = ['appearance', 'notifications', 'push', 'monitoring', 'commands', 'maintenance', 'about'] as const;

  // ---------- Official tool commands ----------
  const runner = new Resource((s) => api.get<RunnerStatus>('/host-commands', undefined, s));
  $effect(() => {
    void live.tools;
    runner.reload();
  });
  const RUNNABLE = [
    'claude plugin update <plugin@marketplace> --scope <user|project|local> --json',
    'claude update',
    'codex update',
    'opencode upgrade',
  ];

  // ---------- Notification preferences (auto-saved) ----------
  let prefs = $state<NotificationPrefs | null>(null);
  let prefsError = $state<unknown>(null);
  let saveState = $state<'idle' | 'saving' | 'saved' | 'error'>('idle');

  async function loadPrefs() {
    try {
      prefs = await api.get<NotificationPrefs>('/settings/notifications');
    } catch (e) {
      prefsError = e;
    }
  }
  const persistPrefs = debounce(async () => {
    if (!prefs) return;
    saveState = 'saving';
    try {
      prefs.utc_offset_minutes = -new Date().getTimezoneOffset();
      prefs = await api.put<NotificationPrefs>('/settings/notifications', $state.snapshot(prefs));
      saveState = 'saved';
    } catch (e) {
      saveState = 'error';
      toasts.error(t('settings.save_failed'), errorMessage(e));
    }
  }, 500);
  function changed() {
    saveState = 'saving';
    persistPrefs();
  }

  function setCategory(c: Category, field: 'enabled' | 'push', v: boolean) {
    if (!prefs) return;
    prefs.categories[c][field] = v;
    changed();
  }
  function toggleTool(tool: ToolId, muted: boolean) {
    if (!prefs) return;
    prefs.muted_tools = muted ? [...prefs.muted_tools, tool] : prefs.muted_tools.filter((x) => x !== tool);
    changed();
  }
  function snooze(hours: number | 'tomorrow' | null) {
    if (!prefs) return;
    if (hours === null) prefs.snooze_until = null;
    else if (hours === 'tomorrow') {
      const d = new Date();
      d.setDate(d.getDate() + 1);
      d.setHours(8, 0, 0, 0);
      prefs.snooze_until = d.toISOString();
    } else prefs.snooze_until = new Date(Date.now() + hours * 3600_000).toISOString();
    changed();
  }
  const snoozed = $derived(!!prefs?.snooze_until && new Date(prefs.snooze_until) > new Date());

  // Muted integrations: show names, allow adding by search.
  let mutedNames = $state<Record<string, string>>({});
  $effect(() => {
    const ids = prefs?.muted_integrations ?? [];
    for (const id of ids) {
      if (mutedNames[id]) continue;
      api
        .get<{ name: string; display_name: string | null }>(`/integrations/${id}`)
        .then((g) => (mutedNames = { ...mutedNames, [id]: g.display_name ?? g.name }))
        .catch(() => (mutedNames = { ...mutedNames, [id]: id }));
    }
  });
  let muteQuery = $state('');
  let muteOptions = $state<Integration[]>([]);
  const searchIntegrations = debounce(async (q: string) => {
    if (!q.trim()) {
      muteOptions = [];
      return;
    }
    const r = await api.get<Paged<Integration>>('/integrations', { q, page_size: 8 }).catch(() => null);
    muteOptions = (r?.items ?? []).filter((g) => !prefs?.muted_integrations.includes(g.id));
  }, 250);
  function mute(g: Integration) {
    if (!prefs) return;
    prefs.muted_integrations = [...prefs.muted_integrations, g.id];
    mutedNames = { ...mutedNames, [g.id]: g.display_name ?? g.name };
    muteQuery = '';
    muteOptions = [];
    changed();
  }
  function unmute(id: string) {
    if (!prefs) return;
    prefs.muted_integrations = prefs.muted_integrations.filter((x) => x !== id);
    changed();
  }

  // ---------- Jobs ----------
  const jobs = new Resource((s) =>
    api.get<{ items: Job[]; worker: WorkerStatus; worker_enabled: boolean }>('/jobs', undefined, s),
  );
  $effect(() => {
    void live.jobs;
    jobs.reload();
  });
  const PRESETS: Record<string, number[]> = {
    inventory_scan: [300, 900, 1800, 3600, 21600],
    check_integration_updates: [3600, 10800, 21600, 43200, 86400],
    check_tool_updates: [3600, 21600, 43200, 86400, 604800],
    cleanup: [21600, 86400, 604800],
  };
  function intervalOptions(j: Job) {
    const list = new Set((PRESETS[j.id] ?? [3600, 86400]).filter((s) => s >= j.min_interval_secs));
    list.add(j.interval_secs);
    return [...list]
      .sort((a, b) => a - b)
      .map((s) => ({ value: String(s), label: t('settings.every', { interval: i18n.duration(s) }) }));
  }
  async function configureJob(j: Job, body: { interval_secs?: number; enabled?: boolean }) {
    try {
      await api.patch(`/jobs/${j.id}`, body);
      jobs.reload();
      toasts.success(t('settings.saved'));
    } catch (e) {
      toasts.error(t('settings.save_failed'), errorMessage(e));
    }
  }
  async function runJob(j: Job) {
    try {
      const r = await api.post<{ started: boolean }>(`/jobs/${j.id}/run`, {});
      toasts.info(
        r.started ? t('settings.job_started', { name: t(`jobs.names.${j.id}`) }) : t('settings.job_already_running'),
      );
      jobs.reload();
    } catch (e) {
      toasts.error(t('settings.job_failed'), errorMessage(e));
    }
  }

  // ---------- Hub settings ----------
  let hub = $state<HubSettings | null>(null);
  let hubSaving = $state(false);
  async function saveHub() {
    if (!hub) return;
    hubSaving = true;
    try {
      hub = await api.put<HubSettings>('/settings', $state.snapshot(hub));
      toasts.success(t('settings.saved'));
    } catch (e) {
      toasts.error(t('settings.save_failed'), errorMessage(e));
    } finally {
      hubSaving = false;
    }
  }

  onMount(async () => {
    loadPrefs();
    api
      .get<HubSettings>('/settings')
      .then((h) => (hub = h))
      .catch(() => {});
    await tick();
    if (location.hash) document.getElementById(location.hash.slice(1))?.scrollIntoView();
  });

  const themeOptions = $derived([
    { value: 'light', label: t('theme.light'), icon: Sun },
    { value: 'dark', label: t('theme.dark'), icon: Moon },
    { value: 'system', label: t('theme.system'), icon: Monitor },
  ]);
  const m = $derived(app.meta);
</script>

<PageHeader title={t('settings.title')} description={t('settings.description')} />

<div class="layout">
  <nav class="toc" aria-label={t('settings.sections')}>
    <ul>
      {#each sections as s (s)}<li><a href="#{s}">{t(`settings.section.${s}`)}</a></li>{/each}
    </ul>
  </nav>

  <div class="content">
    <Panel id="appearance" title={t('settings.section.appearance')}>
      <div class="rows">
        <div class="setting">
          <div class="s-text">
            <span class="s-label" id="lbl-theme">{t('settings.theme')}</span><span class="s-help"
              >{t('settings.theme_help')}</span
            >
          </div>
          <Segmented
            label={t('settings.theme')}
            options={themeOptions}
            value={theme.pref}
            onchange={(v) => theme.set(v as ThemePref)}
          />
        </div>
        <div class="setting">
          <div class="s-text">
            <span class="s-label">{t('settings.language')}</span><span class="s-help"
              >{t('settings.language_help')}</span
            >
          </div>
          <Segmented
            label={t('settings.language')}
            options={LOCALES.map((l) => ({ value: l.id, label: l.label }))}
            value={i18n.locale}
            onchange={(v) => i18n.setLocale(v as Locale)}
          />
        </div>
      </div>
    </Panel>

    <Panel
      id="notifications"
      title={t('settings.section.notifications')}
      description={t('settings.notifications_help')}
    >
      {#snippet actions()}
        <span class="save-state" aria-live="polite">
          {#if saveState === 'saving'}{t('settings.saving')}{:else if saveState === 'saved'}{t(
              'settings.saved',
            )}{:else if saveState === 'error'}<span class="danger-text">{t('settings.not_saved')}</span>{/if}
        </span>
      {/snippet}
      {#if prefsError && !prefs}
        <ErrorState compact error={prefsError} onretry={loadPrefs} />
      {:else if !prefs}
        <Skeleton lines={6} />
      {:else}
        <div class="rows">
          <div class="setting">
            <div class="s-text">
              <span class="s-label">{t('settings.notif_enabled')}</span><span class="s-help"
                >{t('settings.notif_enabled_help')}</span
              >
            </div>
            <Switch bind:checked={prefs.enabled} label={t('settings.notif_enabled')} hideLabel onchange={changed} />
          </div>

          <div class="setting">
            <div class="s-text">
              <span class="s-label">{t('settings.snooze')}</span>
              <span class="s-help"
                >{snoozed && prefs.snooze_until
                  ? t('settings.snoozed_until', { until: i18n.dateTime(prefs.snooze_until) })
                  : t('settings.snooze_help')}</span
              >
            </div>
            <div class="btns">
              {#if snoozed}
                <Button size="sm" icon={X} onclick={() => snooze(null)}>{t('settings.snooze_end')}</Button>
              {:else}
                <Button size="sm" icon={MoonIcon} onclick={() => snooze(1)}>{t('settings.snooze_1h')}</Button>
                <Button size="sm" onclick={() => snooze(4)}>{t('settings.snooze_4h')}</Button>
                <Button size="sm" onclick={() => snooze('tomorrow')}>{t('settings.snooze_tomorrow')}</Button>
              {/if}
            </div>
          </div>

          <div class="setting wrap">
            <div class="s-text">
              <span class="s-label">{t('settings.quiet')}</span><span class="s-help">{t('settings.quiet_help')}</span>
            </div>
            <div class="quiet">
              <Switch
                bind:checked={prefs.quiet_hours.enabled}
                label={t('settings.quiet')}
                hideLabel
                onchange={changed}
              />
              <label class="time"
                ><span>{t('settings.from')}</span><Input
                  size="sm"
                  type="time"
                  bind:value={prefs.quiet_hours.start}
                  disabled={!prefs.quiet_hours.enabled}
                  onchange={changed}
                /></label
              >
              <label class="time"
                ><span>{t('settings.to')}</span><Input
                  size="sm"
                  type="time"
                  bind:value={prefs.quiet_hours.end}
                  disabled={!prefs.quiet_hours.enabled}
                  onchange={changed}
                /></label
              >
            </div>
          </div>
        </div>

        <h3 class="sub-h">{t('settings.categories')}</h3>
        <p class="s-help">{t('settings.categories_help')}</p>
        <div class="table-wrap cats">
          <table class="dtable">
            <thead>
              <tr>
                <th scope="col">{t('settings.category')}</th>
                <th scope="col" class="c">{t('settings.in_center')}</th>
                <th scope="col" class="c">{t('settings.to_system')}</th>
              </tr>
            </thead>
            <tbody>
              {#each CATEGORIES as c (c)}
                <tr>
                  <td
                    ><span class="cat">{t(`categories.${c}`)}</span><span class="sub">{t(`categories_help.${c}`)}</span
                    ></td
                  >
                  <td class="c"
                    ><Switch
                      checked={prefs.categories[c].enabled}
                      label={t('settings.cat_center', { name: t(`categories.${c}`) })}
                      hideLabel
                      onchange={(v) => setCategory(c, 'enabled', v)}
                    /></td
                  >
                  <td class="c"
                    ><Switch
                      checked={prefs.categories[c].push}
                      disabled={!prefs.categories[c].enabled}
                      label={t('settings.cat_push', { name: t(`categories.${c}`) })}
                      hideLabel
                      onchange={(v) => setCategory(c, 'push', v)}
                    /></td
                  >
                </tr>
              {/each}
            </tbody>
          </table>
        </div>

        <div class="rows">
          <div class="setting">
            <div class="s-text">
              <span class="s-label">{t('settings.push_min')}</span><span class="s-help"
                >{t('settings.push_min_help')}</span
              >
            </div>
            <Select
              size="sm"
              aria-label={t('settings.push_min')}
              value={prefs.push_min_priority}
              options={PRIORITIES.map((p) => ({ value: p, label: t(`priority.${p}`) }))}
              onchange={(e) => {
                if (prefs) prefs.push_min_priority = (e.currentTarget as HTMLSelectElement).value as Priority;
                changed();
              }}
            />
          </div>
          <div class="setting">
            <div class="s-text">
              <span class="s-label">{t('settings.push_language')}</span><span class="s-help"
                >{t('settings.push_language_help')}</span
              >
            </div>
            <Select
              size="sm"
              aria-label={t('settings.push_language')}
              value={prefs.push_language}
              options={LOCALES.map((l) => ({ value: l.id, label: l.label }))}
              onchange={(e) => {
                if (prefs) prefs.push_language = (e.currentTarget as HTMLSelectElement).value as Locale;
                changed();
              }}
            />
          </div>
          <div class="setting wrap">
            <div class="s-text">
              <span class="s-label">{t('settings.muted_tools')}</span><span class="s-help"
                >{t('settings.muted_tools_help')}</span
              >
            </div>
            <div class="tools">
              {#each TOOL_IDS as tool (tool)}
                <div class="tool-sw">
                  <ToolChip {tool} muted={prefs.muted_tools.includes(tool)} />
                  <Switch
                    checked={!prefs.muted_tools.includes(tool)}
                    label={t('settings.tool_notifications', { tool: t(`tools.${tool}`) })}
                    hideLabel
                    onchange={(v) => toggleTool(tool, !v)}
                  />
                </div>
              {/each}
            </div>
          </div>
          <div class="setting wrap">
            <div class="s-text">
              <span class="s-label">{t('settings.muted_integrations')}</span><span class="s-help"
                >{t('settings.muted_integrations_help')}</span
              >
            </div>
            <div class="muted-list">
              {#if prefs.muted_integrations.length}
                <ul class="chips">
                  {#each prefs.muted_integrations as id (id)}
                    <li>
                      <span>{mutedNames[id] ?? '…'}</span><IconButton
                        size="sm"
                        icon={X}
                        label={t('settings.unmute', { name: mutedNames[id] ?? id })}
                        onclick={() => unmute(id)}
                      />
                    </li>
                  {/each}
                </ul>
              {/if}
              <div class="mute-search">
                <Input
                  size="sm"
                  type="search"
                  icon={Plus}
                  bind:value={muteQuery}
                  placeholder={t('settings.mute_search')}
                  aria-label={t('settings.mute_search')}
                  oninput={(e) => searchIntegrations((e.currentTarget as HTMLInputElement).value)}
                />
                {#if muteOptions.length}
                  <ul class="options" role="list">
                    {#each muteOptions as g (g.id)}<li>
                        <button type="button" onclick={() => mute(g)}
                          >{g.display_name ?? g.name} <span class="muted">{t(`kinds.${g.kind}`)}</span></button
                        >
                      </li>{/each}
                  </ul>
                {/if}
              </div>
            </div>
          </div>
        </div>

        <details class="advanced">
          <summary>{t('settings.advanced')}</summary>
          <div class="adv-grid">
            <Field id="max-push" label={t('settings.max_push')} hint={t('settings.max_push_help')}>
              {#snippet children({ id, describedby })}<Input
                  {id}
                  size="sm"
                  type="number"
                  min="1"
                  max="120"
                  bind:value={prefs!.max_push_per_hour}
                  aria-describedby={describedby}
                  onchange={changed}
                />{/snippet}
            </Field>
            <Field id="dedup" label={t('settings.dedup')} hint={t('settings.dedup_help')}>
              {#snippet children({ id, describedby })}<Input
                  {id}
                  size="sm"
                  type="number"
                  min="1"
                  max="720"
                  bind:value={prefs!.dedup_window_hours}
                  aria-describedby={describedby}
                  onchange={changed}
                />{/snippet}
            </Field>
            <Field id="retention" label={t('settings.retention')} hint={t('settings.retention_help')}>
              {#snippet children({ id, describedby })}<Input
                  {id}
                  size="sm"
                  type="number"
                  min="7"
                  max="3650"
                  bind:value={prefs!.retention_days}
                  aria-describedby={describedby}
                  onchange={changed}
                />{/snippet}
            </Field>
          </div>
        </details>
      {/if}
    </Panel>

    <Panel id="push" title={t('settings.section.push')}>
      <PushDevices />
    </Panel>

    <Panel id="monitoring" title={t('settings.section.monitoring')} description={t('settings.monitoring_help')}>
      {#if jobs.error && !jobs.data}
        <ErrorState compact error={jobs.error} onretry={() => jobs.reload()} />
      {:else if !jobs.data}
        <Skeleton lines={4} />
      {:else}
        {@const w = jobs.data.worker}
        {#if !jobs.data.worker_enabled}
          <Callout tone="warn" title={t('settings.worker_disabled')}>{t('settings.worker_disabled_body')}</Callout>
        {:else}
          <p class="worker">
            <span class="dot" class:on={w.active}></span>
            {w.active ? t('dashboard.worker.active') : t('dashboard.worker.inactive')}
            {#if w.lease_expires_at}<span class="muted small"
                >· {t('settings.lease')} <DateValue iso={w.lease_expires_at} /></span
              >{/if}
          </p>
        {/if}
        <ul class="jobs">
          {#each jobs.data.items as j (j.id)}
            <li>
              <div class="job-main">
                <span class="s-label">{t(`jobs.names.${j.id}`)}</span>
                <span class="s-help">{t(`jobs.help.${j.id}`)}</span>
                <span class="muted small">
                  {#if j.running}{t('settings.running')}
                  {:else if j.last_finished_at}{t('settings.last_run')}
                    <DateValue iso={j.last_finished_at} /> — {t(`jobs.status.${j.last_status ?? 'unknown'}`)}{/if}
                  {#if j.enabled && j.next_run_at && !j.running}
                    · {t('settings.next_run')} <DateValue iso={j.next_run_at} />{/if}
                </span>
                {#if j.last_error}<span class="danger-text small">{j.last_error}</span>{/if}
                {#if j.consecutive_failures > 1}<Badge tone="warn"
                    >{t('settings.failures', { count: j.consecutive_failures })}</Badge
                  >{/if}
              </div>
              <div class="job-ctl">
                <Select
                  size="sm"
                  aria-label={t('settings.interval_for', { name: t(`jobs.names.${j.id}`) })}
                  value={String(j.interval_secs)}
                  options={intervalOptions(j)}
                  disabled={!j.enabled}
                  onchange={(e) =>
                    configureJob(j, { interval_secs: Number((e.currentTarget as HTMLSelectElement).value) })}
                />
                <Switch
                  checked={j.enabled}
                  label={t('settings.job_enabled', { name: t(`jobs.names.${j.id}`) })}
                  hideLabel
                  onchange={(v) => configureJob(j, { enabled: v })}
                />
                <IconButton
                  size="sm"
                  icon={Play}
                  label={t('settings.run_now')}
                  disabled={j.running}
                  onclick={() => runJob(j)}
                />
              </div>
            </li>
          {/each}
        </ul>
        {#if hub}
          <div class="rows">
            <div class="setting">
              <div class="s-text">
                <span class="s-label">{t('settings.check_on_open')}</span><span class="s-help"
                  >{t('settings.check_on_open_help', { minutes: hub.check_on_open_min_minutes })}</span
                >
              </div>
              <Switch
                bind:checked={hub.check_on_open}
                label={t('settings.check_on_open')}
                hideLabel
                onchange={saveHub}
              />
            </div>
          </div>
        {/if}
        <p class="note">{t('settings.never_auto_update')}</p>
      {/if}
    </Panel>

    <Panel id="commands" title={t('settings.section.commands')} description={t('runner.settings_help')}>
      {#if runner.error && !runner.data}
        <ErrorState error={runner.error} onretry={() => runner.reload()} />
      {:else if !runner.data}
        <Skeleton lines={3} />
      {:else}
        {@const r = runner.data}
        <div class="stack">
          <div class="runner-state">
            {#if r.available}<Badge tone="ok">{t(`runner.mode.${r.mode}`)}</Badge>{:else}<Badge tone="outline"
                >{t('runner.mode.none')}</Badge
              >{/if}
            <Button size="sm" variant="ghost" onclick={() => runner.reload()}>{t('runner.refresh')}</Button>
          </div>
          {#if r.available && r.mode === 'direct'}
            <p>{t('runner.direct_body')}</p>
          {:else if r.available && r.agent}
            <dl class="facts">
              <dt>{t('runner.agent_version')}</dt>
              <dd class="mono">{r.agent.version} ({r.agent.os})</dd>
              <dt>{t('runner.agent_started')}</dt>
              <dd><DateValue iso={r.agent.started_at} mode="absolute" /></dd>
              <dt>{t('runner.agent_heartbeat')}</dt>
              <dd><DateValue iso={r.agent.heartbeat_at} /></dd>
            </dl>
          {:else if r.reason}
            <RunnerHint reason={r.reason} />
          {/if}
          <div>
            <p class="lbl">{t('runner.allowed_title')}</p>
            <ul class="allowed">
              {#each RUNNABLE as c (c)}<li><code>{c}</code></li>{/each}
            </ul>
          </div>
          <p class="note">{t('runner.safety_note')}</p>
        </div>
      {/if}
    </Panel>

    <Panel id="maintenance" title={t('settings.section.maintenance')}>
      {#if !hub}
        <Skeleton lines={3} />
      {:else}
        <form class="adv-grid" onsubmit={(e) => (e.preventDefault(), saveHub())}>
          <Field id="backup-ret" label={t('settings.backup_retention')} hint={t('settings.backup_retention_help')}>
            {#snippet children({ id, describedby })}<Input
                {id}
                size="sm"
                type="number"
                min="1"
                max="3650"
                bind:value={hub!.backup_retention_days}
                aria-describedby={describedby}
              />{/snippet}
          </Field>
          <Field id="missing-ret" label={t('settings.missing_retention')} hint={t('settings.missing_retention_help')}>
            {#snippet children({ id, describedby })}<Input
                {id}
                size="sm"
                type="number"
                min="1"
                max="3650"
                bind:value={hub!.missing_retention_days}
                aria-describedby={describedby}
              />{/snippet}
          </Field>
          <Field id="open-min" label={t('settings.check_on_open_min')} hint={t('settings.check_on_open_min_help')}>
            {#snippet children({ id, describedby })}<Input
                {id}
                size="sm"
                type="number"
                min="5"
                max="1440"
                bind:value={hub!.check_on_open_min_minutes}
                aria-describedby={describedby}
              />{/snippet}
          </Field>
          <div class="form-end">
            <Button type="submit" variant="primary" loading={hubSaving}>{t('common.save')}</Button>
          </div>
        </form>
      {/if}
    </Panel>

    <Panel id="about" title={t('settings.section.about')}>
      {#if m}
        <dl class="facts">
          <dt>{t('settings.version')}</dt>
          <dd class="mono">{m.name} {m.version}</dd>
          <dt>{t('settings.access')}</dt>
          <dd>{m.access_token_required ? t('settings.access_token') : t('settings.access_open')}</dd>
          {#if m.data_dir}<dt>{t('settings.data_dir')}</dt>
            <dd><PathText path={m.data_dir} /></dd>{/if}
          {#if m.home}<dt>{t('settings.home')}</dt>
            <dd><code>{m.home}</code></dd>{/if}
          {#if m.project_roots}<dt>{t('settings.project_roots')}</dt>
            <dd>
              {#if m.project_roots.length}{#each m.project_roots as r (r)}<PathText path={r} /><br />{/each}{:else}<span
                  class="muted">{t('settings.none')}</span
                >{/if}
            </dd>{/if}
          {#if m.writable_roots}<dt>{t('settings.writable_roots')}</dt>
            <dd>
              {#each m.writable_roots as r (r)}<PathText path={r} /><br />{/each}
            </dd>{/if}
          {#if m.host_probe !== undefined}<dt>{t('settings.host_probe')}</dt>
            <dd>
              {m.host_probe
                ? t('settings.host_probe_at', { when: i18n.dateTime(m.host_probe) })
                : t('settings.host_probe_none')}
            </dd>{/if}
          {#if m.github_token !== undefined}<dt>{t('settings.github_token')}</dt>
            <dd>{m.github_token ? t('settings.github_token_yes') : t('settings.github_token_no')}</dd>{/if}
          {#if m.watch_enabled !== undefined}<dt>{t('settings.watcher')}</dt>
            <dd>{m.watch_enabled ? t('common.yes') : t('common.no')}</dd>{/if}
          <dt>{t('settings.source')}</dt>
          <dd><a href={m.repository} target="_blank" rel="noopener noreferrer">{m.repository}</a></dd>
        </dl>
        <p class="note">{t('settings.env_note')}</p>
      {/if}
    </Panel>
  </div>
</div>

<style>
  .layout {
    display: grid;
    grid-template-columns: 200px minmax(0, 1fr);
    gap: var(--s-7);
    align-items: start;
  }
  .toc {
    position: sticky;
    top: calc(var(--topbar-h, 64px) + var(--s-4));
  }
  .toc ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .toc a {
    display: block;
    padding: 6px 10px;
    border-radius: var(--radius-sm);
    color: var(--c-ink-2);
    text-decoration: none;
    font-size: var(--text-sm);
  }
  .toc a:hover {
    background: var(--c-hover);
    color: var(--c-ink);
  }
  @media (max-width: 960px) {
    .layout {
      grid-template-columns: minmax(0, 1fr);
      gap: var(--s-4);
    }
    .toc {
      position: static;
    }
    .toc ul {
      flex-direction: row;
      flex-wrap: wrap;
      gap: var(--s-1);
    }
    .toc a {
      background: var(--c-sunken);
    }
  }
  .content {
    display: flex;
    flex-direction: column;
    gap: var(--s-6);
    min-width: 0;
  }
  .content :global(section[id]) {
    scroll-margin-top: calc(var(--topbar-h, 64px) + var(--s-4));
  }
  .rows {
    display: flex;
    flex-direction: column;
  }
  .setting {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--s-3) var(--s-6);
    padding: var(--s-4) 0;
    border-bottom: 1px solid var(--c-line);
  }
  .rows > .setting:last-child {
    border-bottom: 0;
  }
  .setting.wrap {
    flex-wrap: wrap;
  }
  @media (max-width: 640px) {
    .setting {
      flex-wrap: wrap;
    }
  }
  .s-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 220px;
    flex: 1;
  }
  .s-label {
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
  }
  .s-help {
    font-size: var(--text-xs);
    color: var(--c-muted);
    max-width: 70ch;
  }
  .btns {
    display: flex;
    gap: var(--s-2);
    flex-wrap: wrap;
  }
  .quiet {
    display: flex;
    gap: var(--s-3);
    align-items: center;
    flex-wrap: wrap;
  }
  .time {
    display: inline-flex;
    gap: 6px;
    align-items: center;
    font-size: var(--text-sm);
    color: var(--c-muted);
  }
  .sub-h {
    font-size: var(--text-md);
    margin-top: var(--s-5);
  }
  .cats {
    margin: var(--s-3) 0 var(--s-2);
    border: 1px solid var(--c-line);
    border-radius: var(--radius-md);
  }
  .cats .c {
    text-align: center;
    width: 120px;
  }
  .cat {
    display: block;
    font-size: var(--text-sm);
    font-weight: var(--weight-semibold);
  }
  .tools {
    display: flex;
    gap: var(--s-2) var(--s-5);
    flex-wrap: wrap;
  }
  .tool-sw {
    display: inline-flex;
    align-items: center;
    gap: var(--s-2);
  }
  .muted-list {
    display: flex;
    flex-direction: column;
    gap: var(--s-2);
    min-width: 260px;
  }
  .chips {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: var(--s-1);
  }
  .chips li {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding-left: 10px;
    border-radius: var(--radius-pill);
    background: var(--c-sunken);
    font-size: var(--text-xs);
  }
  .mute-search {
    position: relative;
  }
  .options {
    position: absolute;
    z-index: var(--z-dropdown);
    left: 0;
    right: 0;
    top: calc(100% + 4px);
    margin: 0;
    padding: 4px;
    list-style: none;
    background: var(--c-surface);
    border: 1px solid var(--c-line-strong);
    border-radius: var(--radius-sm);
    box-shadow: var(--shadow-pop);
  }
  .options button {
    width: 100%;
    text-align: left;
    padding: 8px 10px;
    border: 0;
    border-radius: var(--radius-xs);
    background: none;
    font-size: var(--text-sm);
  }
  .options button:hover,
  .options button:focus-visible {
    background: var(--c-hover);
  }
  .advanced {
    margin-top: var(--s-4);
  }
  .advanced summary {
    cursor: pointer;
    font-size: var(--text-sm);
    color: var(--c-ink-2);
  }
  .adv-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
    gap: var(--s-4);
    margin-top: var(--s-3);
    align-items: start;
  }
  .form-end {
    grid-column: 1 / -1;
    display: flex;
    justify-content: flex-end;
  }
  .save-state {
    font-size: var(--text-xs);
    color: var(--c-muted);
  }
  .danger-text {
    color: var(--c-danger);
  }
  .small {
    font-size: var(--text-xs);
  }
  .worker {
    display: flex;
    gap: var(--s-2);
    align-items: center;
    font-size: var(--text-sm);
    margin-bottom: var(--s-3);
    flex-wrap: wrap;
  }
  .dot {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: var(--c-muted);
  }
  .dot.on {
    background: var(--c-ok);
  }
  .jobs {
    list-style: none;
    margin: 0 0 var(--s-2);
    padding: 0;
    border: 1px solid var(--c-line);
    border-radius: var(--radius-md);
  }
  .jobs li {
    display: flex;
    gap: var(--s-3) var(--s-5);
    align-items: center;
    padding: var(--s-4);
    flex-wrap: wrap;
  }
  .jobs li + li {
    border-top: 1px solid var(--c-line);
  }
  .job-main {
    flex: 1;
    min-width: 240px;
    display: flex;
    flex-direction: column;
    gap: 3px;
    align-items: flex-start;
  }
  .job-ctl {
    display: flex;
    gap: var(--s-2);
    align-items: center;
  }
  .note {
    margin-top: var(--s-3);
    font-size: var(--text-xs);
    color: var(--c-muted);
    max-width: 80ch;
  }
  .facts {
    display: grid;
    grid-template-columns: max-content minmax(0, 1fr);
    gap: var(--s-2) var(--s-5);
    margin: 0;
    font-size: var(--text-sm);
  }
  .facts dt {
    color: var(--c-muted);
  }
  .facts dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
  @media (max-width: 560px) {
    .facts {
      grid-template-columns: minmax(0, 1fr);
      gap: 2px;
    }
    .facts dd {
      margin-bottom: var(--s-2);
    }
  }
  .runner-state {
    display: flex;
    align-items: center;
    gap: var(--s-3);
  }
  .allowed {
    margin: var(--s-2) 0 0;
    padding-left: 1.2em;
    font-size: var(--text-sm);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .lbl {
    font-size: var(--text-xs);
    font-weight: var(--weight-semibold);
    color: var(--c-muted);
  }
</style>
