// Runs synchronously before the first paint: applies the saved theme
// (light | dark | system) and language so there is no flash of the wrong theme.
(function () {
  var root = document.documentElement;
  var pref = 'system';
  var lang = 'pt-BR';
  try {
    pref = localStorage.getItem('ginhub.theme') || 'system';
    lang =
      localStorage.getItem('ginhub.lang') ||
      (navigator.language && navigator.language.toLowerCase().indexOf('pt') === 0 ? 'pt-BR' : 'en-US');
  } catch (e) {}
  var dark =
    pref === 'dark' ||
    (pref === 'system' && window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches);
  root.setAttribute('data-theme', dark ? 'dark' : 'light');
  root.setAttribute('data-theme-pref', pref);
  root.setAttribute('lang', lang === 'en-US' ? 'en' : 'pt-BR');
  try {
    if (localStorage.getItem('ginhub.sidebar') === 'collapsed') root.setAttribute('data-sidebar', 'collapsed');
  } catch (e) {}
})();
