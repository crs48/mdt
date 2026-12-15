interface Browser {
  userAgent: string;
  platform?: string;
  maxTouchPoints?: number;
  userAgentData?: { platform?: string; mobile?: boolean };
}

export function desktopPlatform({ userAgent, platform, maxTouchPoints = 0, userAgentData }: Browser) {
  const hints = userAgentData?.platform || '';
  const device = [hints, userAgent, platform].join(' ');
  if (userAgentData?.mobile || /Android|iPhone|iPad|iPod|iOS|Mobile|CrOS|Chrome OS/i.test(device)) return;

  const os = /Macintosh|Mac OS X|Windows|Linux/i.test(userAgent) ? userAgent : hints || platform || '';
  // Desktop-mode iPads report Macintosh and MacIntel.
  if (/Macintosh|MacIntel|macOS|Mac OS X/i.test(os)) {
    return maxTouchPoints > 1 ? undefined : 'mac';
  }

  // Only recommend the x64 builds when the browser doesn't reveal a mismatch.
  if (/\b(arm\w*|aarch64|i[3-6]86|ppc\w*|riscv\w*|s390x)\b/i.test(device)) return;
  if (/Windows|Win32|Win64/i.test(os)) return 'windows';
  if (/Linux/i.test(os)) return 'linux';
}
