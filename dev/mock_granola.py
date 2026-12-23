#!/usr/bin/env python3
"""A stand-in for Granola's sign-in and MCP server, for tests without an account.

usage: mock_granola.py PORT LOG   then run a debug build with OATS_MCP_URL=http://127.0.0.1:PORT/mcp
It is strict where the real one is: PKCE, exact redirect URIs, rotating refresh
tokens. Access tokens are refused once after three calls, to exercise refreshing.
"""
import base64, hashlib, json, re, secrets, sys, urllib.parse as up
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PORT, LOG = int(sys.argv[1]), sys.argv[2]
BASE = f"http://127.0.0.1:{PORT}"
clients, codes, refresh, access, sessions, notes = {}, {}, set(), {}, set(), {}
LINE = re.compile(r"^[^\[\]]+ \[\d\d:\d\d:\d\d\]: .+$")

PEOPLE = {"Ada": "Ada Byron from Example (ada@example.com)", "Grace": "Hopper,Grace M. (grace@example.org)", "Alan": "Turing,Alan (alan@example.org)",
          "Kay": "Kay Antonelli (kay@example.com)", "Joan": "Joan Clarke (joan@example.org)"}
#        id, title, hours ago, people, captured by me, in the team space
PAST = [("not_one", "Weekly sync", 1, ["Ada", "Grace"], False, True), ("not_two", "Hiring debrief: compiler engineer", 3, ["Joan", "Kay", "Alan", "Ada"], True, False),
        ("not_three", "1:1 with Grace", 25, ["Grace"], True, False), ("not_four", "Discovery call: Bletchley", 28, ["Kay", "Alan"], True, True),
        ("not_five", "Quarterly planning", 50, ["Alan", "Joan", "Grace"], False, True)]
NEXT = [("evt_1", "Design review &amp; planning", 0, 1), ("evt_2", "Customer call with Acme", 2, 2.5), ("evt_3", "Daily standup", 21, 21.5), ("evt_4", "Lunch and learn", 23, 24)]
FOLDERS = [("fol_1", "1:1s", "private"), ("fol_2", "Hiring", "private"), ("fol_3", "Customer calls", "workspace"), ("fol_4", "Planning", "workspace")]

def listing(a, now, hours):
    at = lambda h: (now + hours(h)).isoformat(timespec="seconds")
    up = "" if "to_date" not in a else '<upcoming_meetings count="4">\n' + "".join(
        f'<upcoming_meeting id="{i}" title="{t}" meeting_at="{at(s)}" ends_at="{at(e)}">\n</upcoming_meeting>\n' for i, t, s, e in NEXT) + "</upcoming_meetings>\n"
    rows = "".join(f'<meeting id="{i}" title="{n["title"]}" meeting_at="{n["at"]}">\n</meeting>\n' for i, n in notes.items())
    for i, title, ago, who, mine, team in PAST:
        if (a.get("captured_by_me_only") and not mine) or (a.get("workspace_only") and not team) or (a.get("query") and a["query"].lower() not in title.lower()):
            continue
        flags = ('' if mine else ' captured_by_me="false"') + (' is_workspace_visible="true"' if team else '')
        rows += (f'<meeting id="{i}" title="{title}" meeting_at="{at(-ago)}"{flags}>\n<known_participants total="{len(who)}">\n'
                 + ", ".join(PEOPLE[w] for w in who) + "\n</known_participants>\n</meeting>\n")
    return f'<pagination has_more="false" />\n{up}<meetings_data count="5">\n{rows}</meetings_data>'

def log(kind, **data):
    with open(LOG, "a") as f:
        f.write(json.dumps({"kind": kind, **data}) + "\n")

def tool(name, a):
    from datetime import datetime, timedelta, timezone
    now = datetime.now(timezone.utc).astimezone()
    if name == "get_account_info":
        return json.dumps({"email": "ada@example.com", "mcp_plan": "plus", "active_workspace": {"id": "w", "display_name": "Example"}})
    if name == "search_meetings":
        return listing(a, now, lambda h: timedelta(hours=h))
    if name == "get_meetings":
        i = a["meeting_ids"][0]
        n = notes.get(i, {"title": "Weekly sync", "at": now.isoformat(), "notes": ""})
        private = f"<private_notes>\n{n['notes']}\n</private_notes>" if n["notes"] else '<private_notes status="empty" />'
        return (f'<meetings_data count="1">\n<meeting id="{i}" title="{n["title"]}" meeting_at="{n["at"]}" url="https://notes.granola.ai/d/{i}">\n'
                f"{private}\n<known_participants>\n{PEOPLE['Ada']}, {PEOPLE['Grace']}\n</known_participants>\n<summary>\n### Release\n\n- Ship on **Friday**, once the notes are checked\n  - Grace reads through them on Thursday\n- The beta group had no blocking issues\n\n### Hiring\n\n- Two strong candidates for the compiler role\n- <img src=x onerror=alert(1)> First calls are next week\n</summary>\n</meeting>\n</meetings_data>")
    if name == "get_meeting_transcript":
        text = notes.get(a["meeting_id"], {}).get("transcript", "[09:00:49] Microphone: Good morning.\n\n[09:00:51] System audio: Morning. Are we still on for Friday?\n\n[09:00:55] System audio: I can check the notes the day before.\n\n[09:01:02] Microphone: That works. Let's plan on it.\n\n")
        return json.dumps({"id": a["meeting_id"], "transcript": text, "truncated": False})
    if name == "create_meeting_note_from_transcript":
        bad = [l for l in a["transcript"].strip().split("\n") if not LINE.match(l)]
        assert not bad, f"bad transcript line: {bad[0]!r}"
        datetime.fromisoformat(a["meeting_started_at"])
        notes["not_new"] = {"title": a["title"], "at": a["meeting_started_at"], "notes": "", "transcript": a["transcript"]}
        return json.dumps({"outcome": "created", "meeting_id": "not_new", "url": "https://notes.granola.ai/d/not_new"})
    if name == "update_private_notes":
        assert a["purpose"] == "notes"
        notes[a["meeting_id"]]["notes"] += "".join(o["text"] for o in a["operations"])
        return json.dumps({"status": "updated"})
    if name == "list_meeting_folders":
        return json.dumps({"count": 4, "folders": [{"id": i, "title": t, "visibility": v, "parent_folder_id": None} for i, t, v in FOLDERS]})
    if name == "query_granola_meetings":
        return "You agreed to **ship on Friday**. Grace is checking the release notes first."
    if name == "generate_summary":
        return json.dumps({"status": "started"})
    raise AssertionError(f"unknown tool {name}")

TOOLS = ["get_account_info", "list_meeting_folders", "search_meetings", "get_meetings", "get_meeting_transcript", "create_meeting_note_from_transcript",
         "update_private_notes", "generate_summary"]

class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    def log_message(self, *a): pass
    def send(self, code, body, kind="application/json", **headers):
        body = body if isinstance(body, bytes) else json.dumps(body).encode()
        self.send_response(code)
        self.send_header("content-type", kind)
        self.send_header("content-length", str(len(body)))
        for k, v in headers.items(): self.send_header(k.replace("_", "-"), v)
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        url = up.urlparse(self.path)
        q = dict(up.parse_qsl(url.query))
        if url.path == "/.well-known/oauth-protected-resource/mcp":
            return self.send(200, {"resource": BASE + "/mcp", "authorization_servers": [BASE]})
        if url.path == "/.well-known/oauth-authorization-server":
            return self.send(200, {"issuer": BASE, "authorization_endpoint": BASE + "/authorize", "token_endpoint": BASE + "/token",
                                   "registration_endpoint": BASE + "/register", "revocation_endpoint": BASE + "/revoke"})
        if url.path == "/authorize":
            assert q["redirect_uri"] in clients[q["client_id"]] and q["code_challenge_method"] == "S256" and "offline_access" in q["scope"]
            code = secrets.token_hex(8)
            codes[code] = q
            return self.send(302, b"", location=q["redirect_uri"] + "?" + up.urlencode({"code": code, "state": q["state"], "iss": BASE}))
        self.send(404, {})

    def do_POST(self):
        raw = self.rfile.read(int(self.headers["content-length"])).decode()
        if self.path == "/register":
            cid = "client_" + secrets.token_hex(4)
            clients[cid] = json.loads(raw)["redirect_uris"]
            return self.send(201, {"client_id": cid})
        if self.path in ("/token", "/revoke"):
            return self.token(dict(up.parse_qsl(raw)))
        self.mcp(json.loads(raw))

    def token(self, q):
        if self.path == "/revoke":
            refresh.discard(q["token"]); log("revoked")
            return self.send(200, {})
        if q["grant_type"] == "authorization_code":
            c = codes.pop(q["code"], None)
            digest = base64.urlsafe_b64encode(hashlib.sha256(q["code_verifier"].encode()).digest()).rstrip(b"=").decode()
            ok = c and digest == c["code_challenge"] and c["redirect_uri"] == q["redirect_uri"] and c["client_id"] == q["client_id"]
        else:
            ok = q["refresh_token"] in refresh
            refresh.discard(q["refresh_token"])
        log("token", grant=q["grant_type"], ok=bool(ok))
        if not ok: return self.send(400, {"error": "invalid_grant"})
        a, r = secrets.token_hex(8), secrets.token_hex(8)
        access[a] = 0; refresh.add(r)
        self.send(200, {"access_token": a, "refresh_token": r, "expires_in": 3600, "token_type": "Bearer"})

    def mcp(self, m):
        token = self.headers.get("authorization", "").removeprefix("Bearer ")
        if m["method"] == "tools/call" and token in access:
            access[token] += 1
            if access[token] == 4 and len(access) == 1: access.pop(token)
        if token not in access: return self.send(401, {"message": "Unauthorized"})
        if m["method"] == "initialize":
            sid = secrets.token_hex(8); sessions.add(sid)
            return self.send(200, {"jsonrpc": "2.0", "id": m["id"], "result": {"protocolVersion": "2025-06-18", "capabilities": {}}}, mcp_session_id=sid)
        if self.headers.get("mcp-session-id") not in sessions: return self.send(404, {})
        if "id" not in m: return self.send(202, b"")
        if m["method"] == "tools/list":
            result = {"tools": [{"name": n} for n in TOOLS]}
        else:
            name, args = m["params"]["name"], m["params"]["arguments"]
            log("tool", name=name, args=args)
            try: result = {"content": [{"type": "text", "text": tool(name, args)}, {"type": "text", "text": '{"conversation_id":"c"}'}]}
            except Exception as e: result = {"isError": True, "content": [{"type": "text", "text": str(e)}]}
        body = "event: message\ndata: " + json.dumps({"jsonrpc": "2.0", "id": m["id"], "result": result}) + "\n\n"
        self.send(200, body.encode(), "text/event-stream")

ThreadingHTTPServer(("127.0.0.1", PORT), Handler).serve_forever()
