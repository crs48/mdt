#!/usr/bin/env python3
"""Exercise the actual MDT binary without public network access or user data."""
import json
from pathlib import Path
import signal
import subprocess
import tempfile
import sys

binary = str(Path(sys.argv[1] if len(sys.argv) > 1 else 'target/debug/mdt').resolve())

def call(profile, *args, stdin=None, expected=0):
    result = subprocess.run([binary, '--profile', str(profile), *args], input=stdin, text=True, capture_output=True)
    assert result.returncode == expected, (args, result.returncode, result.stdout, result.stderr)
    value = json.loads(result.stdout)
    assert value['schema_version'] == 1
    assert value['ok'] == (expected == 0)
    return value

with tempfile.TemporaryDirectory(prefix='mdt-agent-check-') as directory:
    root = Path(directory)
    call(root, 'init', '--name', 'CLI integration fixture')
    schema = call(root, 'schema')['data']['request']
    assert schema['oneOf']
    daemon = subprocess.Popen([binary, '--profile', str(root), 'serve', '--local-only'], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    try:
        ready = json.loads(daemon.stdout.readline())
        assert ready['ok'] and ready['data']['ticket'].startswith('mdt1:')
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
        call(root, 'query', '--limit', '0', expected=2)
        mcp_input = '\n'.join(json.dumps(value) for value in [
            {'jsonrpc':'2.0','id':1,'method':'initialize','params':{'protocolVersion':'2025-11-25','capabilities':{},'clientInfo':{'name':'fixture','version':'1'}}},
            {'jsonrpc':'2.0','method':'notifications/initialized'},
            {'jsonrpc':'2.0','id':2,'method':'tools/call','params':{'name':'library_stats','arguments':{}}},
        ]) + '\n'
        result = subprocess.run([binary,'--profile',str(root),'mcp'],input=mcp_input,text=True,capture_output=True,check=True)
        messages = [json.loads(line) for line in result.stdout.splitlines()]
        assert len(messages) == 2 and messages[0]['result']['protocolVersion'] == '2025-11-25'
        assert messages[1]['result']['structuredContent']['result']['posts'] == 2
    finally:
        daemon.send_signal(signal.SIGINT)
        daemon.communicate(timeout=10)
print('PASS: JSON contract, running-daemon posting, stdin, attachments, idempotency, pagination, signed reads, argument errors, private contact import, and MCP coexistence.')
