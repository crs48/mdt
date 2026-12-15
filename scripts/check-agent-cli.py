#!/usr/bin/env python3
"""Exercise the actual MDT binary without public network access or user data."""
import hashlib
import json
import os
from pathlib import Path
import signal
import subprocess
import tempfile
import sys

binary = str(Path(sys.argv[1] if len(sys.argv) > 1 else 'target/debug/mdt').resolve())

def environment(profile):
    return {**os.environ, 'MDT_EPHEMERAL_PROFILE': str(profile)}

def call(profile, *args, stdin=None, expected=0):
    result = subprocess.run([binary, '--profile', str(profile), *args], env=environment(profile), input=stdin, text=True, capture_output=True)
    assert result.returncode == expected, (args, result.returncode, result.stdout, result.stderr)
    value = json.loads(result.stdout)
    assert value['schema_version'] == 1
    assert value['ok'] == (expected == 0)
    return value

with tempfile.TemporaryDirectory(prefix='mdt-agent-check-') as directory:
    root = Path(directory)
    call(root, 'init', '--name', 'CLI integration fixture')
    description = call(root, 'schema')['data']
    limits = description['limits']
    assert limits['header_bytes'] == 64 * 1024
    assert limits['body_bytes'] == 256 * 1024
    assert limits['file_bytes'] == limits['wire_bytes'] == 512 * 1024
    schema = description['request']
    assert schema['oneOf']
    daemon = subprocess.Popen([binary, '--profile', str(root), 'serve', '--local-only'], env=environment(root), stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    try:
        ready = json.loads(daemon.stdout.readline())
        assert ready['ok'] and ready['data']['ticket'].startswith('mdt1:')
        policy = call(root, 'seeding')['data']
        assert policy['config'] == {'mode':'auto','network':'unknown'}
        assert policy['limits']['connections'] == 2
        policy = call(root, 'seeding', '--mode', 'full', '--network', 'unmetered')['data']
        assert policy['limits']['connections'] == 16
        assert call(root, 'rpc', '-', stdin=json.dumps({'method':'seeding','mode':'off'}))['data']['limits']['connections'] == 0
        call(root, 'seeding', '--mode', 'auto', '--network', 'unknown')
        contact = root / 'fixture.vcf'
        contact.write_text('BEGIN:VCARD\nVERSION:3.0\nUID:fixture-1\nFN:Example Person\nEMAIL:fixture@example.com\nTEL:+15551234567\nEND:VCARD\n')
        imported = call(root, 'import-contacts', str(contact))['data']
        assert imported['added'] == 1
        assert call(root, 'import-contacts', str(contact))['data']['duplicates'] == 1
        assert call(root, 'contacts-status')['data']['contacts'] == 1
        media = root / 'fixture.txt'
        media.write_text('Shared media fixture')
        first = call(root, 'post', '--stdin', '--literal', '--attach', str(media), '--idempotency-key', 'fixture-1', stdin='An **agent** post')['data']['post']
        again = call(root, 'post', '-', '--literal', '--attach', str(media), '--idempotency-key', 'fixture-1', stdin='An **agent** post')['data']
        assert again['post']['id'] == first['id'] and again['replayed']
        conflict = call(root, 'post', '-', '--literal', '--idempotency-key', 'fixture-1', stdin='Changed body', expected=1)
        assert conflict['error']['code'] == 'idempotency_conflict'
        second = call(root, 'rpc', '-', stdin=json.dumps({'method':'post', 'body':'Second post', 'resolve_mentions':False, 'idempotency_key':'fixture-2'}))['data']['post']
        page = call(root, 'query', '--limit', '1')['data']
        next_page = call(root, 'query', '--limit', '1', '--cursor', json.dumps(page['next']))['data']
        assert page['posts'][0]['id'] != next_page['posts'][0]['id'] and next_page['next'] is None
        read = call(root, 'read', first['id'])['data']
        assert read['signature'] and read['metadata']['attachments']
        assert read['metadata']['format'] == 'mdt.post.v5'
        canonical = f"+++\n{read['header']}+++\n{read['body']}".encode('utf-8')
        assert read['id'] == hashlib.sha256(canonical).hexdigest()
        call(root, 'query', '--limit', '0', expected=2)
        mcp_input = '\n'.join(json.dumps(value) for value in [
            {'jsonrpc':'2.0','id':1,'method':'initialize','params':{'protocolVersion':'2025-11-25','capabilities':{},'clientInfo':{'name':'fixture','version':'1'}}},
            {'jsonrpc':'2.0','method':'notifications/initialized'},
            {'jsonrpc':'2.0','id':2,'method':'tools/call','params':{'name':'library_stats','arguments':{}}},
        ]) + '\n'
        result = subprocess.run([binary,'--profile',str(root),'mcp'],env=environment(root),input=mcp_input,text=True,capture_output=True,check=True)
        messages = [json.loads(line) for line in result.stdout.splitlines()]
        assert len(messages) == 2 and messages[0]['result']['protocolVersion'] == '2025-11-25'
        assert messages[1]['result']['structuredContent']['result']['posts'] == 2

        # Portable commands share the live app's store and publication pipeline.
        draft = Path(call(root, 'draft', 'new')['data']['path'])
        assert draft.read_text().startswith('+++\n')
        (draft.parent / 'media').mkdir(exist_ok=True)
        (draft.parent / 'media' / 'notes.txt').write_text('Portable agent media')
        draft.write_text(draft.read_text().replace('Write your post here.', 'Portable **Markdown**\n\n[Notes](media/notes.txt)'))
        prepared = call(root, 'draft', 'validate', str(draft))['data']
        assert len(prepared['attachments']) == 1
        portable = call(root, 'publish', str(draft), '--literal')['data']
        assert call(root, 'publish', str(draft), '--literal')['data']['replayed']
        retained = Path(call(root, 'path', portable['post']['id'])['data']['path'])
        assert retained.read_text().startswith('+++\n')
        assert (root / 'social.toml').is_file()
        bundle = root / 'portable.mdt.zip'
        call(root, 'export', portable['post']['id'], str(bundle))
        assert call(root, 'verify', str(bundle))['data']['missing_media'] == []
        recipient = root / 'recipient'
        call(recipient, 'init', '--name', 'Portable recipient')
        imported = call(recipient, 'ingest', str(bundle))['data']
        assert imported['post'] == portable['post'] and not imported['missing_media']
        assert not call(recipient, 'query')['data']['posts']
        assert len(call(recipient, 'query', '--include-private')['data']['posts']) == 1
        assert call(recipient, 'index', 'rebuild')['data']['public'] == 0
        account = call(root, 'status')['data']['author']
        queued = root / 'outbox' / 'agent-ready-job'
        queued.mkdir(parents=True)
        (queued / 'post.md').write_text('Queued by an agent')
        assert not call(root, 'watch', '--publish-outbox', '--account', account, '--once')['data']['processed']
        (queued / '.ready').touch()
        watched = call(root, 'watch', '--publish-outbox', '--account', account, '--once')['data']['processed']
        assert len(watched) == 1 and watched[0]['ok']
        assert call(root, 'index', 'rebuild')['data']['public'] == 4
        original = portable['post']['id']
        left = call(root, 'revise', original, '-', '--idempotency-key', 'edit-left', stdin='Left revision')['data']['post']
        assert call(root, 'revise', original, '-', '--idempotency-key', 'edit-left', stdin='Left revision')['data']['replayed']
        right = call(root, 'revise', original, '-', '--idempotency-key', 'edit-right', stdin='Right revision')['data']['post']
        assert len(call(root, 'history', original)['data']['heads']) == 2
        merged = call(root, 'revise', left['id'], '-', '--parent', right['id'], '--idempotency-key', 'merge', stdin='Merged revision')['data']['post']
        assert call(root, 'history', original)['data']['heads'] == [merged['id']]
        editable = Path(call(root, 'draft', 'edit', merged['id'])['data']['path'])
        editable.write_text(editable.read_text().replace('Merged revision', 'Edited with a portable draft'))
        final = call(root, 'publish', str(editable), '--literal')['data']['post']
        assert final['metadata']['revision']['parents'] == [merged['id']]
        assert call(root, 'publish', str(editable), '--literal')['data']['replayed']
        assert call(root, 'read', original)['data'] == portable['post']
        flat = root / 'flat-export'
        assert call(root, 'library', 'export', str(flat), '--flat')['data']['documents'] == 8
        for index, file in enumerate(flat.glob('*.mdt')):
            file.rename(flat / f'arbitrary-{index}.bin')
        reconstructed = root / 'reconstructed'
        result = call(reconstructed, 'library', 'import', str(flat))['data']
        assert result['imported'] == 8 and not result['diagnostics']['invalid'] and result['missing_media'] == 0
        assert not call(reconstructed, 'query')['data']['posts']
        assert call(reconstructed, 'history', final['id'], '--include-private')['data']['heads'] == [final['id']]
        assert call(reconstructed, 'library', 'organize')['data']['original_files_retained']
        assert call(reconstructed, 'read', final['id'], '--include-private')['data'] == final
        withdrawn = call(root, 'withdraw', original, '--reason', 'Retain history, remove public indexing')['data']
        assert withdrawn['content_retained'] and not withdrawn['delivered']
        assert call(root, 'withdraw', final['id'], '--reason', 'Retain history, remove public indexing')['data']['replayed']
        call(root, 'read', final['id'], expected=1)
        assert call(root, 'read', final['id'], '--include-private')['data'] == final
        history = call(root, 'history', original, '--include-private')['data']
        assert history['withdrawn'] and not history['heads']
        assert history['withdrawals'] == [withdrawn['withdrawal']['id']]
        assert all(item['id'] != final['id'] for item in call(root, 'query', '--include-private')['data']['posts'])
        call(root, 'revise', final['id'], '-', stdin='Accidental resurrection', expected=1)
        visible_export = root / 'after-withdrawal'
        assert call(root, 'library', 'export', str(visible_export), '--flat')['data']['documents'] == 4
        assert not (visible_export / f'{original}.mdt').exists()
    finally:
        daemon.send_signal(signal.SIGINT)
        daemon.communicate(timeout=10)
    # Losing a cache must not lose posts or create new publication requests.
    for database in ('mdt.sqlite', 'social-graph.sqlite', 'private-contacts.sqlite', 'discovery.sqlite'):
        for suffix in ('', '-wal', '-shm'):
            (root / (database + suffix)).unlink(missing_ok=True)
    assert call(root, 'status')['data']['library']['posts'] == 9
    assert call(root, 'history', original, '--include-private')['data']['withdrawn']
    assert call(root, 'read', first['id'])['data'] == first
    assert call(root, 'contacts-status')['data']['contacts'] == 1
    assert call(root, 'import-contacts', str(contact))['data']['duplicates'] == 1
    assert len(call(root, 'index', 'rebuild')['data']['rebuilt_indexes']) == 4
print('PASS: JSON contract, running-daemon posting, attachments, idempotency, pagination, signed reads, private contacts, MCP, TOML drafts/settings, bundles, watched publication, signed edits/branches/merges, revision drafts, arbitrary flat filenames, metadata-derived organization, private imports, retained withdrawals with public suppression, and recovery after deleting all local SQLite indexes.')
