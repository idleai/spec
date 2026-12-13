(() => {
  const visible = (selector, root = document) => [...root.querySelectorAll(selector)].filter(e => e.getClientRects().length);
  let panels = visible('[role=tabpanel]');
  if (panels.length !== 1) panels = visible('main');
  if (panels.length !== 1) return false;
  const root = panels[0];
  const closed = visible('[role=treeitem][aria-expanded=false], [role=tree] button[aria-expanded=false]', root);
  if (closed.length) { closed[0].click(); return true; }
  let moved = false;
  for (const element of new Set([document.scrollingElement, root, ...root.querySelectorAll('*')])) {
    if (!element || !element.clientHeight || element.scrollHeight <= element.clientHeight + 2) continue;
    if (element !== document.scrollingElement && !/auto|scroll/.test(getComputedStyle(element).overflowY)) continue;
    const before = element.scrollTop;
    element.scrollTop += Math.max(1, Math.floor(element.clientHeight * 0.8));
    if (element.scrollTop > before + 1) moved = true;
  }
  if (!moved) {
    let next = visible('button, [role=button]', root).filter(e => !e.disabled &&
      /^(load more|show more|next page)$/i.test((e.getAttribute('aria-label') || e.innerText).trim()));
    if (next.length !== 1) next = visible('a[rel=next]', root);
    if (next.length === 1) next[0].click();
  }
  return moved;
})()
