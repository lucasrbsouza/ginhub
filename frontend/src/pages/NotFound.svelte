<script lang="ts">
  import { Compass } from '@lucide/svelte';
  import EmptyState from '../lib/ds/EmptyState.svelte';
  import Button from '../lib/ds/Button.svelte';
  import { t } from '../lib/i18n/index.svelte';
</script>

<EmptyState icon={Compass} title={t('notfound.title')} body={t('notfound.body')}>
  {#snippet actions()}<Button href="/" variant="primary">{t('notfound.home')}</Button>{/snippet}
</EmptyState>
