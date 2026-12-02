const prefix = "<!-- mdt.audience ";

export function readAudience(body: string) {
  if (!body.startsWith(prefix)) return;
  const boundary = body.indexOf("\n");
  const line = body
    .slice(0, boundary < 0 ? body.length : boundary)
    .replace(/\r$/, "");
  if (
    !line.endsWith(" -->") ||
    new TextEncoder().encode(line.slice(prefix.length)).length > 2048
  )
    return;
  try {
    const fields = JSON.parse(line.slice(prefix.length, -4));
    if (
      typeof fields?.id !== "string" ||
      !/^[\w-]{16}$/.test(fields.id) ||
      typeof fields.label !== "string" ||
      !fields.label.trim() ||
      new TextEncoder().encode(fields.label).length > 80 ||
      /\p{Cc}/u.test(fields.label)
    )
      return;
    return {
      label: fields.label as string,
      body: boundary < 0 ? "" : body.slice(boundary + 1).replace(/^\r?\n/, ""),
    };
  } catch {
    return;
  }
}
