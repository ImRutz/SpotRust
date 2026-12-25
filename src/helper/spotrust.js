/* Spotrust helper — injected into Spotify's xpui.spa by `spotrust patch`.
 * Runtime side of Spotrust: hides ad slots and upgrade prompts, and
 * (optionally) podcast, episode and audiobook shelves on the Home view.
 */
(function () {
  'use strict';
  if (window.Spotrust && window.Spotrust.version) return;

  var CONFIG = __SPOTRUST_CONFIG__;

  var AD_SELECTORS = [
    '[data-testid="ad-slot"]',
    '[data-testid="ad-banner"]',
    '[data-testid="advertisement"]',
    '[data-testid="home-ad-slot"]',
    '[data-testid="ad-container"]',
    '[data-testid="leaderboard-ad"]',
    '[aria-label="Advertisement"]',
    '.ad-slot',
    'iframe[src*="ads."]',
    'iframe[src*="doubleclick"]',
    'iframe[src*="googlesyndication"]'
  ];

  var UPGRADE_SELECTORS = [
    '[data-testid="upgrade-button"]',
    '[data-testid="xpui-upgrade-button"]',
    '[data-testid="upgrade-to-premium-button"]',
    'button[data-testid="pricing-upgrade-button"]'
  ];

  var PODCAST_SHELF_PATTERN = /\b(podcasts?|episodes?|audiobooks?)\b/i;

  var hiddenCount = 0;
  var podcastHiddenCount = 0;

  function mark(el, attr) {
    if (!el || el.getAttribute(attr) === '1') return false;
    el.setAttribute(attr, '1');
    return true;
  }

  function hideMatching(scope, selectors, attr) {
    var changed = 0;
    selectors.forEach(function (selector) {
      var nodes = scope.querySelectorAll(selector);
      for (var i = 0; i < nodes.length; i++) {
        if (mark(nodes[i], attr)) changed++;
      }
    });
    return changed;
  }

  function hideAds() {
    var changed = hideMatching(document, AD_SELECTORS, 'data-spotrust-hidden');
    if (CONFIG.hideUpgrade) {
      changed += hideMatching(document, UPGRADE_SELECTORS, 'data-spotrust-hidden');
    }
    hiddenCount += changed;
    return changed;
  }

  function shelfLabel(section) {
    var aria = section.getAttribute('aria-label') || '';
    if (aria) return aria;
    var header = section.querySelector(
      'h1, h2, h3, [data-testid="shelf-header"], [data-testid="section-header"]'
    );
    return header ? (header.textContent || '') : '';
  }

  function hidePodcastShelves() {
    if (!CONFIG.hidePodcasts) return 0;
    var sections = document.querySelectorAll('main section, [data-testid="home-section"]');
    var changed = 0;
    for (var i = 0; i < sections.length; i++) {
      var section = sections[i];
      if (section.getAttribute('data-spotrust-podcast-hidden') === '1') continue;
      if (PODCAST_SHELF_PATTERN.test(shelfLabel(section))) {
        section.setAttribute('data-spotrust-podcast-hidden', '1');
        changed++;
      }
    }
    podcastHiddenCount += changed;
    return changed;
  }

  function run() {
    var ads = hideAds();
    var shelves = hidePodcastShelves();
    return { hidden: ads, podcastShelves: shelves };
  }

  var pending = null;
  function schedule() {
    if (pending) return;
    pending = setTimeout(function () {
      pending = null;
      run();
    }, 200);
  }

  function start() {
    run();
    var target = document.body || document.documentElement;
    if (target && window.MutationObserver) {
      new MutationObserver(schedule).observe(target, { childList: true, subtree: true });
    }
    document.documentElement.setAttribute('data-spotrust', CONFIG.version);
  }

  window.Spotrust = {
    version: CONFIG.version,
    generator: CONFIG.generator,
    config: CONFIG,
    run: run,
    hideAds: hideAds,
    hidePodcastShelves: hidePodcastShelves,
    stats: function () {
      return { hidden: hiddenCount, podcastShelves: podcastHiddenCount };
    }
  };

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', start);
  } else {
    start();
  }
})();
