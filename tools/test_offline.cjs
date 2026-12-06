const assert = require("node:assert/strict");
const browserType = require("playwright")[process.env.GLYPH_TEST_ENGINE || "chromium"];

async function offlinePage(browser, options = {}) {
  // WebKit's offline emulation also disables file: navigation on Windows.
  // Observe its real local requests without enabling network interception.
  const page = await browser.newPage({...options, offline: browserType.name() !== "webkit"});
  page.on("request", request => {
    assert.doesNotMatch(request.url(), /^https?:/i, "The standalone editor requested a network resource");
  });
  return page;
}

module.exports = {browserType, offlinePage};
