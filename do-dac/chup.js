// Chụp lại hai ảnh YouTube giả cùng danh sách nút: node do-dac/chup.js (cần Playwright)
const { chromium } = require('playwright'), fs = require('fs'), d = __dirname;
(async () => {
  const b = await chromium.launch(), p = await b.newPage({ viewport: { width: 1024, height: 768 } });
  for (const [n, mute] of [['youtube-tat-tieng', 1], ['youtube', 0]]) {
    await p.goto(`file://${d}/man-hinh/youtube.html?mute=${mute}`);
    await p.waitForTimeout(200);
    await p.screenshot({ path: `${d}/${n}.jpg`, type: 'jpeg', quality: 80 });
    const l = await p.evaluate(() => [...document.querySelectorAll('[data-b]')].map(e => {
      const r = e.getBoundingClientRect(), at = (v, len) => Math.round(v * 1000 / len);
      return `${e.dataset.b} ${JSON.stringify(e.dataset.n || e.textContent.trim())} @${at(r.x + r.width / 2, 1024)},${at(r.y + r.height / 2, 768)}`;
    }));
    const head = 'Controls (from Windows; names, coordinates and ON/OFF states are exact, prefer them over your eyes):\n';
    fs.writeFileSync(`${d}/${n}.json`, JSON.stringify(head + l.join('\n')));
  }
  await b.close();
})();
