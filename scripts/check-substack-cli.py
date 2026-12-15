#!/usr/bin/env python3
"""Exercise Substack CLI/RPC import and file recovery without accounts or network access."""
import json
import os
from pathlib import Path
import signal
import subprocess
import tempfile
import zipfile

binary = str(Path('target/debug/mdt').resolve())

def call(profile, *args, stdin=None):
    result = subprocess.run([binary, '--profile', str(profile), *args], input=stdin,
                            text=True, capture_output=True, timeout=90)
    assert result.returncode == 0, (args, result.stdout, result.stderr)
    value = json.loads(result.stdout)
    assert value['schema_version'] == 1 and value['ok'], value
    return value['data']

with tempfile.TemporaryDirectory(prefix='mdt-substack-cli-') as directory:
    root = Path(directory)
    profile = root / 'profile'
    os.environ['MDT_EPHEMERAL_PROFILE'] = str(profile)
    archive = root / 'export.zip'
    with zipfile.ZipFile(archive, 'w') as bundle:
        bundle.writestr('posts.csv', 'post_id,post_date,is_published,title,subtitle\n123.article,2025-01-01T00:00:00Z,true,Portable history,A long article\n')
        bundle.writestr('posts/123.article.html', '<p>SubstackFixture ' + 'A paragraph. ' * 2500 + '</p><img src="../media/photo.png" alt="A figure">')
        bundle.writestr('media/photo.png', b'fixture media')
        bundle.writestr('email_list.private.csv', 'email\nprivate@example.com\n')
    call(profile, 'init', '--name', 'Substack CLI fixture')
    schema = call(profile, 'schema')
    assert 'substack_import' in json.dumps(schema['request'])
    assert schema['limits']['body_bytes'] == 262144 and schema['limits']['attachments'] == 32
    daemon = subprocess.Popen([binary, '--profile', str(profile), 'serve', '--local-only'],
                              stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    try:
        assert json.loads(daemon.stdout.readline())['ok']
        first = call(profile, 'substack', 'import', '--archive', str(archive), '--publication', 'https://writer.substack.com')
        assert (first['imported'], first['media'], first['failed']) == (1, 1, 0), first
        second = call(profile, 'rpc', '-', stdin=json.dumps({'method':'substack_import', 'archive':str(archive), 'publication':'https://writer.substack.com'}))
        assert (second['imported'], second['duplicates']) == (0, 1), second
        assert call(profile, 'query', 'SubstackFixture')['posts'] == []
        entry = call(profile, 'query', 'SubstackFixture', '--include-private')['posts'][0]
        assert entry['body_truncated']
        post = call(profile, 'read', entry['id'], '--include-private')
        assert len(post['body']) > 16384 and post['metadata']['source']['platform'] == 'substack'
        assert 'private@example.com' not in post['body']
        exported = root / 'article.mdt'
        call(profile, 'export', post['id'], str(exported))
        call(profile, 'verify', str(exported))
        assert (root / 'media' / post['metadata']['attachments'][0]['hash']).is_file()
        call(profile, 'substack', 'disconnect')
    finally:
        daemon.send_signal(signal.SIGINT)
        daemon.communicate(timeout=30)
    # Reopen from the authoritative files and journal after discarding the SQL projection.
    for suffix in ('', '-wal', '-shm'):
        (profile / ('mdt.sqlite' + suffix)).unlink(missing_ok=True)
    call(profile, 'index', 'rebuild')
    restored = call(profile, 'query', 'SubstackFixture', '--include-private')['posts']
    assert [p['id'] for p in restored] == [post['id']]
    assert call(profile, 'query', 'SubstackFixture')['posts'] == []
print('Substack CLI/RPC: private long-form import, media export, retry deduplication, schema and file recovery passed.')
