// Exercise the browser verifier against the actual Rust CLI's signed documents.
import assert from 'node:assert/strict';
import {execFileSync} from 'node:child_process';
import {mkdtempSync,rmSync,readFileSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {verify} from '../apps/web/src/signature.ts';
const profile=mkdtempSync(join(tmpdir(),'mdt-web-signatures-'));
try {
  const result=JSON.parse(execFileSync('target/debug/mdt',['--profile',profile,'post','--stdin','--literal'],{input:'# Hello 🌎\n\nUnicode: café / 你好 / 𝄞\n\n```mermaid\ngraph LR\n A-->B\n```\n',encoding:'utf8'}));
  assert.equal(result.ok,true);
  const post=result.data.post;
  assert.equal(post.metadata.format,'mdt.post.v2');
  await verify(post);
  const circle = JSON.parse(execFileSync('target/debug/mdt', ['--profile',profile,'rpc','-'], {input:JSON.stringify({method:'save_circle',label:'Oakland Friends'}),encoding:'utf8'})).data;
  const addressed = JSON.parse(execFileSync('target/debug/mdt', ['--profile',profile,'post','--stdin','--literal','--circle',circle.id], {input:'Walk?',encoding:'utf8'})).data.post;
  assert.equal(addressed.metadata.format, post.metadata.format);
  assert.ok(addressed.body.includes(circle.id));
  await verify(addressed);
  await assert.rejects(verify({...addressed,body:addressed.body.replace('Oakland Friends','Public')}));
  const article=JSON.parse(execFileSync('target/debug/mdt',['--profile',profile,'post','--stdin','--literal'],{input:'# Long article\n\n'+ 'Paragraph with **formatting**.\n\n'.repeat(2000),encoding:'utf8'})).data.post;
  assert.ok(article.body.length > 16384);
  await verify(article);
  const revision=JSON.parse(execFileSync('target/debug/mdt',['--profile',profile,'revise',post.id,'-','--idempotency-key','web-revision'],{input:'A new signed version 🌎',encoding:'utf8'})).data.post;
  await verify(revision);
  await assert.rejects(verify({...revision,metadata:{...revision.metadata,revision:{...revision.metadata.revision,root:'f'.repeat(64)}}}));
  const withdrawal=JSON.parse(execFileSync('target/debug/mdt',['--profile',profile,'withdraw',post.id,'--reason','Withdrawn 🌎'],{encoding:'utf8'})).data.withdrawal;
  await verify(withdrawal);
  assert.equal(withdrawal.metadata.format,'mdt.withdrawal.v1');
  await assert.rejects(verify({...withdrawal,metadata:{...withdrawal.metadata,withdrawal:{...withdrawal.metadata.withdrawal,root:'f'.repeat(64)}}}));
  const legacyText=readFileSync('crates/mdt-core/tests/fixtures/legacy-post.md','utf8');
  const boundary=legacyText.indexOf('\n---\n',4);
  const header=JSON.parse(legacyText.slice(4,boundary));
  await verify({...header,body:legacyText.slice(boundary+5)});
  await assert.rejects(verify({...post,body:post.body+' changed'}));
  const signature=(post.signature.startsWith('00')?'01':'00')+post.signature.slice(2);
  await assert.rejects(verify({...post,signature}));
  process.stdout.write('Rust → browser signatures: v1 legacy file, v2 Unicode post, long article, revision and withdrawal verified; content, ancestry and signature tampering rejected.\n');
} finally {rmSync(profile,{recursive:true,force:true});}
