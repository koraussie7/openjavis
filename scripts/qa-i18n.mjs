export default async function run(page, ui) {
  // 1) 한국어 브라우저인 척 (navigator.language = ko-KR) 후 재로드 → 자동 감지 검증
  const ctx = page.context();
  await ctx.addInitScript(() => {
    Object.defineProperty(navigator, 'language', { get: () => 'ko-KR' });
    Object.defineProperty(navigator, 'languages', { get: () => ['ko-KR', 'ko', 'en'] });
  });
  await page.goto('http://127.0.0.1:8181/');
  await page.waitForTimeout(800);
  const auto = await page.evaluate(() => ({
    htmlLang: document.documentElement.lang,
    bodyStart: document.body.innerText.slice(0, 120),
  }));

  // 2) 저장된 언어 없이 ko 버튼 클릭 → 전환 검증
  const snap = await ui.snapshot();
  const koRef = snap.match(/@(e\d+) button "한국어"/)?.[1];
  let clicked = null;
  if (koRef) {
    await ui.click('@' + koRef);
    await page.waitForTimeout(500);
    clicked = await page.evaluate(() => ({
      htmlLang: document.documentElement.lang,
      bodyStart: document.body.innerText.slice(0, 160),
      hasKorean: /[가-힣]/.test(document.body.innerText),
    }));
  }
  return { autoDetect: auto, afterKoClick: clicked, koButtonFound: !!koRef };
}
