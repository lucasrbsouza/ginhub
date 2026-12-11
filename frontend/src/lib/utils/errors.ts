import { ApiError } from '../api/client';
import { i18n } from '../i18n/index.svelte';

/** Human message for an error: translated by error code when known,
 * otherwise the server's own message. */
export function errorMessage(e: unknown): string {
  if (e instanceof ApiError) {
    if (e.isNetwork) return i18n.t('errors.offline_body');
    const key = `errors.codes.${e.code}`;
    if (i18n.has(key)) return i18n.t(key);
    return e.message || i18n.t('errors.generic_body');
  }
  if (e instanceof Error) {
    const key = `errors.codes.${e.message}`;
    if (i18n.has(key)) return i18n.t(key);
    return e.message;
  }
  return i18n.t('errors.generic_body');
}
