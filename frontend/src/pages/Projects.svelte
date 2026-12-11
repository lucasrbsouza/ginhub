<script lang="ts">
  import { FolderPlus, Plus, Pencil, Trash2, FolderSearch, MoreHorizontal, FolderX, Check, X } from '@lucide/svelte';
  import { api } from '../lib/api/client';
  import type { Project } from '../lib/api/types';
  import PageHeader from '../layouts/PageHeader.svelte';
  import Panel from '../lib/ds/Panel.svelte';
  import Field from '../lib/ds/Field.svelte';
  import Input from '../lib/ds/Input.svelte';
  import Button from '../lib/ds/Button.svelte';
  import IconButton from '../lib/ds/IconButton.svelte';
  import Menu from '../lib/ds/Menu.svelte';
  import Badge from '../lib/ds/Badge.svelte';
  import Callout from '../lib/ds/Callout.svelte';
  import Skeleton from '../lib/ds/Skeleton.svelte';
  import ErrorState from '../lib/ds/ErrorState.svelte';
  import EmptyState from '../lib/ds/EmptyState.svelte';
  import ConfirmDialog from '../lib/ds/ConfirmDialog.svelte';
  import PathText from '../lib/components/PathText.svelte';
  import DateValue from '../lib/components/DateValue.svelte';
  import { Resource } from '../lib/utils/resource.svelte';
  import { live } from '../lib/state/live.svelte';
  import { toasts } from '../lib/state/toasts.svelte';
  import { t } from '../lib/i18n/index.svelte';
  import { errorMessage } from '../lib/utils/errors';
  import { tildePath } from '../lib/utils/format';
  import { app } from '../lib/state/app.svelte';

  interface Suggestion {
    path: string;
    name: string;
    markers: string[];
  }

  const res = new Resource((s) => api.get<{ items: Project[]; roots: string[] }>('/projects', undefined, s));
  const sug = new Resource((s) => api.get<{ items: Suggestion[] }>('/projects/suggestions', undefined, s));
  $effect(() => {
    void live.inventory;
    res.reload();
  });
  let showSuggestions = $state(false);

  let path = $state('');
  let name = $state('');
  let pathError = $state<string | null>(null);
  let adding = $state(false);
  async function add(e?: SubmitEvent, target?: Suggestion) {
    e?.preventDefault();
    pathError = null;
    const p = target?.path ?? path.trim();
    if (!p) {
      pathError = t('projects.path_required');
      return;
    }
    adding = true;
    try {
      const proj = await api.post<Project>('/projects', { path: p, name: target ? target.name : name.trim() || null });
      toasts.success(t('projects.added', { name: proj.name }), t('projects.added_body'));
      if (!target) {
        path = '';
        name = '';
      }
      res.reload();
      if (showSuggestions) sug.reload();
      live.inventory++;
    } catch (err) {
      if (target) toasts.error(t('projects.add_failed'), errorMessage(err));
      else pathError = errorMessage(err);
    } finally {
      adding = false;
    }
  }

  let editing = $state<string | null>(null);
  let editName = $state('');
  async function rename(p: Project) {
    try {
      await api.patch(`/projects/${p.id}`, { name: editName.trim() });
      editing = null;
      res.reload();
    } catch (err) {
      toasts.error(t('projects.rename_failed'), errorMessage(err));
    }
  }

  let removing = $state<Project | null>(null);
  let removeOpen = $state(false);
  let busy = $state(false);
  async function remove() {
    if (!removing) return;
    busy = true;
    try {
      await api.del(`/projects/${removing.id}`);
      toasts.success(t('projects.removed', { name: removing.name }));
      removeOpen = false;
      res.reload();
    } catch (err) {
      toasts.error(t('projects.remove_failed'), errorMessage(err));
    } finally {
      busy = false;
    }
  }

  const roots = $derived(res.data?.roots ?? app.meta?.project_roots ?? []);
</script>

<PageHeader title={t('projects.title')} description={t('projects.description')} />

<div class="layout">
  <div class="main">
    <Panel flush title={t('projects.registered')} id="pl">
      {#if res.error && !res.data}
        <div class="pad"><ErrorState error={res.error} onretry={() => res.reload()} /></div>
      {:else if !res.data}
        <div class="pad"><Skeleton lines={4} height="20px" /></div>
      {:else if res.data.items.length === 0}
        <EmptyState icon={FolderPlus} title={t('projects.empty')} body={t('projects.empty_body')} />
      {:else}
        <div class="table-wrap">
          <table class="dtable stack-mobile">
            <thead>
              <tr>
                <th scope="col">{t('common.name')}</th>
                <th scope="col">{t('projects.integrations')}</th>
                <th scope="col">{t('common.update')}</th>
                <th scope="col">{t('projects.last_scan')}</th>
                <th scope="col" class="col-actions"><span class="sr-only">{t('common.actions')}</span></th>
              </tr>
            </thead>
            <tbody>
              {#each res.data.items as p (p.id)}
                <tr>
                  <td data-label="">
                    {#if editing === p.id}
                      <form class="rename" onsubmit={(e) => (e.preventDefault(), rename(p))}>
                        <Input size="sm" bind:value={editName} aria-label={t('projects.new_name')} autofocus />
                        <IconButton size="sm" type="submit" icon={Check} label={t('common.save')} />
                        <IconButton size="sm" icon={X} label={t('common.cancel')} onclick={() => (editing = null)} />
                      </form>
                    {:else}
                      <a class="primary-link" href="/inventory?project_id={p.id}&scope=local">{p.name}</a>
                      {#if p.status !== 'ok'}<Badge tone="danger" icon={FolderX}>{t('projects.missing')}</Badge>{/if}
                    {/if}
                    <span class="sub"><PathText path={p.path} /></span>
                  </td>
                  <td data-label={t('projects.integrations')} class="small">
                    {#if p.installations}{t('tools.counts', { skills: p.skills, plugins: p.plugins })}{:else}<span
                        class="muted"
                      >
                        {t('projects.none_found')}
                      </span>{/if}
                  </td>
                  <td data-label={t('common.update')} class="small">
                    {#if p.updates_available}<a href="/updates?project_id={p.id}" class="warn-text">
                        {t('inventory.n_updates', { count: p.updates_available })}
                      </a>{:else}<span class="muted">—</span>{/if}
                  </td>
                  <td data-label={t('projects.last_scan')} class="small"><DateValue iso={p.last_scanned_at} /></td>
                  <td class="col-actions" data-label="">
                    <Menu
                      label={t('projects.actions', { name: p.name })}
                      items={[
                        {
                          id: 'rename',
                          label: t('projects.rename'),
                          icon: Pencil,
                          onselect: () => ((editing = p.id), (editName = p.name)),
                        },
                        {
                          id: 'remove',
                          label: t('projects.stop_monitoring'),
                          icon: Trash2,
                          tone: 'danger',
                          onselect: () => ((removing = p), (removeOpen = true)),
                        },
                      ]}
                    >
                      {#snippet trigger({ props })}<IconButton
                          icon={MoreHorizontal}
                          label={t('projects.actions', { name: p.name })}
                          tooltip={false}
                          {...props}
                        />{/snippet}
                    </Menu>
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
    </Panel>

    <Panel title={t('projects.suggestions')} description={t('projects.suggestions_body')} id="ps">
      {#snippet actions()}
        {#if !showSuggestions}
          <Button
            size="sm"
            icon={FolderSearch}
            disabled={roots.length === 0}
            onclick={() => ((showSuggestions = true), sug.reload())}
          >
            {t('projects.find')}
          </Button>
        {/if}
      {/snippet}
      {#if showSuggestions}
        {#if sug.error}
          <ErrorState compact error={sug.error} onretry={() => sug.reload()} />
        {:else if !sug.data}
          <Skeleton lines={3} />
        {:else if sug.data.items.length === 0}
          <p class="muted small">{t('projects.no_suggestions')}</p>
        {:else}
          <ul class="sugs">
            {#each sug.data.items as s (s.path)}
              <li>
                <span class="s-main"><strong>{s.name}</strong> <PathText path={s.path} /></span>
                <span class="markers">
                  {#each s.markers as m (m)}<code>{m}</code>{/each}
                </span>
                <Button size="sm" icon={Plus} disabled={adding} onclick={() => add(undefined, s)}>
                  {t('projects.monitor')}
                </Button>
              </li>
            {/each}
          </ul>
        {/if}
      {/if}
    </Panel>
  </div>

  <aside class="side">
    <Panel title={t('projects.add_title')} id="pa" headingLevel={2}>
      <form class="add" onsubmit={add} novalidate>
        <Field id="proj-path" label={t('projects.path')} hint={t('projects.path_hint')} error={pathError}>
          {#snippet children({ id, describedby, invalid })}
            <Input
              {id}
              bind:value={path}
              mono
              placeholder={roots[0] ? `${roots[0]}/my-project` : '/path/to/project'}
              aria-describedby={describedby}
              {invalid}
              autocomplete="off"
              spellcheck="false"
            />
          {/snippet}
        </Field>
        <Field id="proj-name" label={t('projects.name')} optional={t('common.optional')}>
          {#snippet children({ id })}<Input {id} bind:value={name} autocomplete="off" />{/snippet}
        </Field>
        <Button type="submit" variant="primary" icon={FolderPlus} loading={adding} block>{t('projects.add')}</Button>
      </form>
    </Panel>
    <Callout tone="info" title={t('projects.roots_title')}>
      {#if roots.length}
        <p>{t('projects.roots_body')}</p>
        <ul class="roots">
          {#each roots as r (r)}<li><code>{tildePath(r, app.meta?.home)}</code></li>{/each}
        </ul>
      {:else}
        <p>{t('projects.no_roots')}</p>
      {/if}
      <p class="small">{t('projects.roots_how')}</p>
    </Callout>
  </aside>
</div>

<ConfirmDialog
  bind:open={removeOpen}
  title={t('projects.remove_title', { name: removing?.name ?? '' })}
  confirmLabel={t('projects.stop_monitoring')}
  tone="danger"
  {busy}
  onconfirm={remove}
>
  <p>{t('projects.remove_body')}</p>
  {#if removing}<p><PathText path={removing.path} /></p>{/if}
</ConfirmDialog>

<style>
  .layout {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 340px;
    gap: var(--s-6);
    align-items: start;
  }
  @media (max-width: 1100px) {
    .layout {
      grid-template-columns: minmax(0, 1fr);
    }
    .side {
      order: -1;
    }
  }
  .main,
  .side {
    display: flex;
    flex-direction: column;
    gap: var(--s-5);
    min-width: 0;
  }
  .pad {
    padding: var(--s-5);
  }
  .small {
    font-size: var(--text-xs);
  }
  .warn-text {
    color: var(--c-warn);
    font-weight: var(--weight-semibold);
  }
  .rename {
    display: flex;
    gap: 4px;
    align-items: center;
  }
  .add {
    display: flex;
    flex-direction: column;
    gap: var(--s-4);
  }
  .sugs {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
  }
  .sugs li {
    display: flex;
    align-items: center;
    gap: var(--s-3);
    flex-wrap: wrap;
    padding: var(--s-2) 0;
  }
  .sugs li + li {
    border-top: 1px solid var(--c-line);
  }
  .s-main {
    flex: 1;
    min-width: 200px;
    display: flex;
    flex-direction: column;
    font-size: var(--text-sm);
  }
  .markers {
    display: flex;
    gap: 4px;
  }
  .markers code {
    font-size: 0.72rem;
  }
  .roots {
    margin: var(--s-2) 0;
    padding-left: 1.1em;
  }
</style>
