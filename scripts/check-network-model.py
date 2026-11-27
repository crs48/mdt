#!/usr/bin/env python3
"""Check model units, scaling and finite-sample accounting; no network access."""
from dataclasses import replace
from pathlib import Path
import runpy

model = runpy.run_path(str(Path(__file__).with_name('model-network-scale.py')))
a = model['Assumptions']()
capacity = model['capacity']
small, large = capacity(10**6,a), capacity(10**9,a)
assert large['concurrent_online_devices'] == small['concurrent_online_devices'] * 1000
assert large['retained_bytes_per_custodian_mean'] == small['retained_bytes_per_custodian_mean']
more_copies = capacity(10**9,replace(a,copies=6))
assert more_copies['retained_post_and_media_bytes_all_copies'] == large['retained_post_and_media_bytes_all_copies'] * 2
assert more_copies['concurrent_online_devices'] == large['concurrent_online_devices']
no_media = capacity(10**9,replace(a,media_bytes=0))
assert no_media['retained_post_and_media_bytes_all_copies'] == large['new_posts_per_day'] * 1024 * 90 * 3
sample = model['sampled_topology'](20261126,10000,requests=20000)
assert sample == model['sampled_topology'](20261126,10000,requests=20000)
for case in sample['availability'].values():
    assert 0 <= case['unavailable_before_region_failure'] <= case['unavailable_after_region_failure'] <= 10000
for name in ['load_without_extra_caches','load_with_64_extra_caches_for_top_100_objects']:
    case = sample[name]
    assert case['served_requests'] + case['unavailable_requests'] == 20000
    assert case['peak_peer_requests'] >= case['p99_peer_requests'] >= 0
    assert case['requests_exceeding_500_per_peer_capacity'] <= case['served_requests']
assert sample['availability']['diverse_copies']['unavailable_after_region_failure'] < sample['availability']['colocated_copies']['unavailable_after_region_failure']
print('PASS: capacity units, population scaling, copy and media sensitivity, reproducibility, regional failure and request accounting.')
