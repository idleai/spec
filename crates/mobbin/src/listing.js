(() => {
  const visible = selector => [...document.querySelectorAll(selector)].filter(e => e.getClientRects().length);
  let panels = visible('[role=tabpanel]');
  if (panels.length !== 1) panels = visible('main');
  if (panels.length !== 1) return null;
  return [...panels[0].querySelectorAll('a[href]')].filter(e => e.getClientRects().length).map(e => e.href);
})()
