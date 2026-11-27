export const draft = '## A small discovery\n\nA **signed document** travels with its media. Inline math: $E=mc^2$.\n\n- Public by default\n- Yours to keep\n\n```rust\nlet post = sign(markdown);\n```';
export const posts = Array.from({ length: 1000 }, (_, index) => ({
  id: index + 1,
  author: `Writer ${index % 20 + 1}`,
  body: `### Field note ${index + 1}\n\nA **small idea**, a shared file, and a little \`Markdown\`. This is post ${index + 1} of the same 1,000-post fixture.\n\n${index % 5 === 0 ? '- Local storage\n- Peer replication\n- Verifiable signatures' : 'Good ideas deserve to travel. Keep a copy, pass it on, and make something useful.'}`,
}));
