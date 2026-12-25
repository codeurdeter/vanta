// The empty page that waits out of sight. It leaves by itself for the page it is given: in its place, not after it, so that the
// back arrow never returns here.
chrome.tabs.getCurrent().then(own=>{
  chrome.runtime.onMessage.addListener((m,sender,answer)=>{
    if(sender.id!==chrome.runtime.id || !m.go || m.tab!==own?.id) return;
    answer(true); location.replace(m.go);
  });
  // The bar reads this title: a page can be sent here, by this number.
  document.title='Vanta spare, ready '+own?.id;
});
// Come back to all the same (it had been asleep, and another page was put after it): go on to that page.
if(performance.getEntriesByType('navigation')[0]?.type==='back_forward') history.forward();
