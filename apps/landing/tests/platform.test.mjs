import assert from 'node:assert/strict';
import test from 'node:test';
import { desktopPlatform } from '../src/lib/platform.ts';

for (const [os, browser] of [
  ['mac', { userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)' }],
  ['mac', { userAgent: '', userAgentData: { platform: 'macOS' } }],
  ['windows', { userAgent: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64)', platform: 'Win32', maxTouchPoints: 5 }],
  ['windows', { userAgent: 'Windows NT 10.0; Win64; x64', platform: 'MacIntel' }],
  ['windows', { userAgent: '', userAgentData: { platform: 'Windows' } }],
  ['linux', { userAgent: 'Mozilla/5.0 (X11; Ubuntu; Linux x86_64)' }],
  ['linux', { userAgent: '', platform: 'Linux x86_64' }],
]) {
  test(`Recommend ${os} for ${JSON.stringify(browser)}`, () => {
    assert.equal(desktopPlatform(browser), os);
  });
}

for (const browser of [
  { userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)', platform: 'MacIntel', maxTouchPoints: 5 },
  { userAgent: 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)' },
  { userAgent: 'Mozilla/5.0 (Linux; Android 15; tablet)' },
  { userAgent: 'Linux', userAgentData: { mobile: true } },
  { userAgent: 'Mozilla/5.0 (X11; CrOS x86_64)', platform: 'Linux x86_64' },
  { userAgent: 'X11; Linux aarch64' },
  { userAgent: 'Windows NT 10.0; ARM64' },
  { userAgent: 'Linux i686' },
  { userAgent: 'FreeBSD' },
  { userAgent: '' },
]) {
  test(`Show every option without a recommendation for ${JSON.stringify(browser)}`, () => {
    assert.equal(desktopPlatform(browser), undefined);
  });
}
