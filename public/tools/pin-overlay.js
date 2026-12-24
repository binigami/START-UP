(() => {
  const image = document.querySelector('img');
  const output = document.querySelector('output');
  const invoke = action => window.__TAURI__.core.invoke('pin_action', {action});
  let opacity = 100, timer;
  function hint(text) {
    output.textContent = String(text);
    output.hidden = false;
    clearTimeout(timer);
    timer = setTimeout(() => { output.hidden = true; }, 1600);
  }
  function adjust(value) {
    opacity = Math.max(35, Math.min(100, value));
    image.style.opacity = String(opacity / 100);
  }
  invoke('load').then(data => {
    image.src = 'data:image/png;base64,' + data.png;
    adjust(data.opacity);
  }).catch(hint);
  image.addEventListener('pointerdown', event => {
    if (event.button === 0) void invoke('drag').catch(hint);
  });
  window.addEventListener('wheel', event => {
    event.preventDefault();
    adjust(opacity - 5 * Math.sign(event.deltaY));
    hint(opacity + '%');
  }, {passive:false});
  window.addEventListener('keydown', event => {
    if (event.key === 'Escape') void invoke('close').catch(hint);
  });
  for (const button of document.querySelectorAll('button')) {
    button.onclick = async () => {
      button.disabled = true;
      try {
        await invoke(button.dataset.action);
        if (button.dataset.action === 'copy') hint('PNG copied');
      } catch (err) { hint(err); }
      finally { button.disabled = false; }
    };
  }
})();
