# python3 -I netlog.py NET.JSON : which addresses the browser looked up or connected to, from its own log.
import json, sys, collections
text = open(sys.argv[1], encoding="utf-8", errors="replace").read()
try: log = json.loads(text)
except json.JSONDecodeError: log = json.loads(text.rstrip().rstrip(",") + "]}")
kinds = {number: name for name, number in log["constants"]["logEventTypes"].items()}
seen = collections.Counter()
for one in log["events"]:
    kind, more = kinds[one["type"]], one.get("params", {})
    if kind in ("TCP_CONNECT_ATTEMPT", "UDP_CONNECT", "UDP_BYTES_SENT", "HOST_RESOLVER_MANAGER_REQUEST", "HOST_RESOLVER_DNS_TASK", "HOST_RESOLVER_SYSTEM_TASK", "URL_REQUEST_START_JOB", "TCP_CONNECT"):
        what = more.get("address") or more.get("host") or more.get("url") or more.get("hostname") or ""
        if what: seen[kind, str(what)[:110]] += 1
for (kind, what), many in sorted(seen.items()): print(f"{many:4} {kind:32} {what}")
