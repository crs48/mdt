// Exercise the browser verifier against the actual Rust CLI's signed documents.
import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import {mkdtempSync,rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {verify} from '../apps/web/src/signature.ts';
const profile=mkdtempSync(join(tmpdir(),'mdt-web-signatures-'));
try {
  const result=JSON.parse(execFileSync('target/debug/mdt',['--profile',profile,'post','--stdin','--literal'],{input:'# Hello 🌎\n\nUnicode: café / 你好 / 𝄞\n\n```mermaid\ngraph LR\n A-->B\n```\n',encoding:'utf8'}));
  assert.equal(result.ok,true);
  const post=result.data.post;
  await verify(post);
  await assert.rejects(verify({...post,body:post.body+' changed'}));
  const signature=(post.signature.startsWith('00')?'01':'00')+post.signature.slice(2);
  await assert.rejects(verify({...post,signature}));
  process.stdout.write('Rust → browser signatures: Unicode document verified; content and signature tampering rejected.\n');
} finally {rmSync(profile,{recursive:true,force:true});}
