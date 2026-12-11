<script lang="ts">
  import { KeyRound } from '@lucide/svelte';
  import Logo from '../lib/components/Logo.svelte';
  import Field from '../lib/ds/Field.svelte';
  import Input from '../lib/ds/Input.svelte';
  import Button from '../lib/ds/Button.svelte';
  import { api, ApiError } from '../lib/api/client';
  import { app } from '../lib/state/app.svelte';
  import { t } from '../lib/i18n/index.svelte';

  let token = $state('');
  let error = $state<string | null>(null);
  let busy = $state(false);

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    busy = true;
    error = null;
    try {
      await api.post('/auth', { token });
      await app.loadMeta();
      location.reload();
    } catch (err) {
      error = err instanceof ApiError && err.status === 401 ? t('auth.invalid') : t('errors.generic_body');
    } finally {
      busy = false;
    }
  }
</script>

<main class="auth">
  <form class="card" onsubmit={submit} novalidate>
    <Logo />
    <h1>{t('auth.title')}</h1>
    <p class="muted">{t('auth.body')}</p>
    <Field id="token" label={t('auth.token')} {error} hint={t('auth.hint')}>
      {#snippet children({ id, describedby, invalid })}
        <Input
          {id}
          type="password"
          bind:value={token}
          autocomplete="current-password"
          aria-describedby={describedby}
          {invalid}
          required
          mono
        />
      {/snippet}
    </Field>
    <Button type="submit" variant="primary" icon={KeyRound} loading={busy} block>{t('auth.submit')}</Button>
  </form>
</main>

<style>
  .auth {
    min-height: 100dvh;
    display: grid;
    place-items: center;
    padding: var(--s-6);
  }
  .card {
    width: min(420px, 100%);
    display: flex;
    flex-direction: column;
    gap: var(--s-4);
    padding: var(--s-8);
    background: var(--c-surface);
    border: 1px solid var(--c-line);
    border-radius: var(--radius-lg);
  }
  h1 {
    font-size: var(--text-2xl);
  }
</style>
