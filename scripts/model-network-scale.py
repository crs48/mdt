#!/usr/bin/env python3
"""Capacity arithmetic + sampled placement/load model. No sockets, not a network benchmark."""
import argparse
import json
import math
import random
from collections import Counter
from dataclasses import asdict, dataclass


@dataclass(frozen=True)
class Assumptions:
    devices_per_account: float = 1.2
    online_fraction: float = 0.1
    powered_fraction_of_online: float = 0.15
    custodian_availability: float = 0.9
    daily_active_fraction: float = 0.2
    posts_per_active_day: float = 1
    views_per_active_day: float = 100
    markdown_bytes: int = 1024
    media_post_fraction: float = 0.25
    media_bytes: int = 2 * 1024 * 1024
    copies: int = 3
    retention_days: int = 90
    proposed_heartbeat_seconds: int = 300
    routing_record_bytes: int = 1536
    directory_copies: int = 3
    assumed_future_shard_writes_per_second: int = 2000
    shard_utilization: float = 0.5
    relayed_traffic_fraction: float = 0.2


def capacity(accounts, a):
    online = accounts * a.devices_per_account * a.online_fraction
    online_seeders = online * a.powered_fraction_of_online
    custodians = online_seeders / a.custodian_availability
    posts = accounts * a.daily_active_fraction * a.posts_per_active_day
    average_post = a.markdown_bytes + a.media_post_fraction * a.media_bytes
    corpus = posts * average_post * a.retention_days * a.copies
    writes = online / a.proposed_heartbeat_seconds * a.directory_copies
    views = accounts * a.daily_active_fraction * a.views_per_active_day
    delivery = views * average_post  # includes assumed media; no local/cache hit deduction
    return {
        "accounts": accounts,
        "concurrent_online_devices": round(online),
        "online_powered_seeders": round(online_seeders),
        "assumed_custodian_pool": round(custodians),
        "current_60s_heartbeat_requests_per_second": online / 60,
        "current_120_writes_per_minute_trackers_minimum_heartbeat_only": math.ceil(online / 120),
        "proposed_presence_writes_per_second_including_directory_copies": writes,
        "proposed_directory_shards_at_assumed_capacity": math.ceil(writes / (a.assumed_future_shard_writes_per_second * a.shard_utilization)),
        "presence_storage_bytes_including_directory_copies": online * a.routing_record_bytes * a.directory_copies,
        "new_posts_per_day": posts,
        "retained_post_and_media_bytes_all_copies": corpus,
        "retained_bytes_per_custodian_mean": corpus / custodians,
        "view_delivery_bytes_per_day": delivery,
        "view_delivery_bytes_per_online_seeder_per_day_mean": delivery / online_seeders,
        "relay_egress_bytes_per_second": delivery / 86400 * a.relayed_traffic_fraction,
        "metadata": "Arithmetic only. Excludes social graph, inventory indexes, transport overhead, repair, subscriber copies and unbounded archive history. Future shard capacity is an assumption, not measured MDT capacity.",
    }


def sampled_topology(seed, objects, peers=10000, domains=20, copies=3, availability=0.9, requests=200000):
    """Fixed population sample, independent of requested account count. Domains model operators/regions."""
    rng = random.Random(seed)
    per_domain = peers // domains
    online = [rng.random() < availability for _ in range(peers)]
    failed_domain = 0
    available = [up and i // per_domain != failed_domain for i, up in enumerate(online)]

    def place(diverse, count=copies):
        if diverse and count <= domains:
            groups = rng.sample(range(domains), count)
            return [group * per_domain + rng.randrange(per_domain) for group in groups]
        if diverse:
            return rng.sample(range(peers), count)
        group = rng.randrange(domains)
        return [group * per_domain + i for i in rng.sample(range(per_domain), count)]

    def availability_case(diverse):
        unavailable_before = unavailable_after = 0
        for _ in range(objects):
            chosen = place(diverse)
            unavailable_before += not any(online[i] for i in chosen)
            unavailable_after += not any(available[i] for i in chosen)
        return {"sampled_objects": objects, "unavailable_before_region_failure": unavailable_before,
                "unavailable_after_region_failure": unavailable_after,
                "unavailable_fraction_after_region_failure": unavailable_after / objects}

    cases = {"colocated_copies": availability_case(False), "diverse_copies": availability_case(True)}
    hot_objects = min(objects, 10000)
    placements = [place(True) for _ in range(hot_objects)]
    expanded = [list(dict.fromkeys(chosen + place(True, 64))) if i < 100 else chosen for i, chosen in enumerate(placements)]
    # Same sampled workload for both policies: Zipf exponent 1.2 with replacement.
    workload = rng.choices(range(hot_objects), weights=[1 / (i+1)**1.2 for i in range(hot_objects)], k=requests)
    def load_case(candidates):
        loads = Counter()
        missed = 0
        live = [[i for i in chosen if available[i]] for chosen in candidates]
        route_rng = random.Random(seed+1)
        for index in workload:
            if live[index]:
                loads[route_rng.choice(live[index])] += 1
            else:
                missed += 1
        values = sorted(loads.get(i,0) for i in range(peers))
        return {"requests": requests, "unavailable_requests": missed, "peak_peer_requests": values[-1],
                "p99_peer_requests": values[math.ceil(0.99*peers)-1],
                "peers_over_500_requests_in_sample_window": sum(v > 500 for v in values),
                "requests_exceeding_500_per_peer_capacity": sum(max(v-500,0) for v in values),
                "served_requests": sum(values)}
    return {"kind": "sampled placement and request allocation, not packet/event simulation",
            "seed": seed, "peers": peers, "domains": domains, "failed_domains": 1,
            "per_peer_independent_online_probability": availability, "copies": copies,
            "availability": cases, "load_without_extra_caches": load_case(placements),
            "load_with_64_extra_caches_for_top_100_objects": load_case(expanded),
            "limitations": "Omits routing, bandwidth, queues, repair time, correlated household churn, malicious nodes and real mobile energy. Equal peer capacity; extra hot copies assumed already present. Availability snapshot is not a durability SLA."}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--accounts", type=int, nargs="+", default=[10**6,10**7,10**8,10**9])
    parser.add_argument("--sample-objects", type=int, default=100000)
    parser.add_argument("--seed", type=int, default=20261126)
    parser.add_argument("--online-fraction", type=float, default=0.1)
    parser.add_argument("--media-mib", type=float, default=2)
    parser.add_argument("--copies", type=int, default=3)
    parser.add_argument("--retention-days", type=int, default=90)
    args = parser.parse_args()
    if not (all(0 < n <= 10**12 for n in args.accounts) and 1 <= args.sample_objects <= 1000000
            and 1 <= args.copies <= 10 and 0 < args.online_fraction <= 1 and 0 <= args.media_mib <= 50 and 1 <= args.retention_days <= 36500):
        parser.error("Invalid population, sample size, fraction, media size or retention")
    assumptions = Assumptions(copies=args.copies, online_fraction=args.online_fraction, media_bytes=round(args.media_mib*1024*1024), retention_days=args.retention_days)
    print(json.dumps({"model_version":1,"assumptions":asdict(assumptions),
                      "capacity":[capacity(n,assumptions) for n in args.accounts],
                      "sample":sampled_topology(args.seed,args.sample_objects,copies=args.copies)}, indent=2))


if __name__ == "__main__":
    main()
