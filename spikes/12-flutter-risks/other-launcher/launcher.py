"""Another launcher for Cakrawala: a list in the terminal, only with what Python brings.

python3 launcher.py FOLDER
"""

import json
import os
import subprocess
import sys
import threading
import time
import urllib.error
import urllib.request
from pathlib import Path
from urllib.parse import parse_qs, quote, urlsplit

# Never through a proxy of this computer, or the key would go there.
_direct = urllib.request.build_opener(urllib.request.ProxyHandler({}))


class Core:
    def __init__(self, folder: str) -> None:
        program = os.environ.get("CAKRAWALA", "cakrawala")
        self.process = subprocess.Popen([program, "board", "--no-open", folder], stdout=subprocess.PIPE, text=True, encoding="utf-8")
        for line in self.process.stdout:
            if "The board is at " in line:
                address = urlsplit(line.split("The board is at ")[1].strip())
                break
        else:
            sys.exit("the core did not start")
        threading.Thread(target=self.process.stdout.read, daemon=True).start()
        self.start = f"http://{address.netloc}"
        self.key = parse_qs(address.fragment)["key"][0]
        self.proof = None
        self.at = None

    def ask(self, path: str, body=None):
        data = None if body is None else json.dumps(body).encode()
        request = urllib.request.Request(self.start + path, data, {"Cakrawala-Key": self.key, "Content-Type": "application/json"})
        try:
            answer = _direct.open(request, timeout=60)
        except urllib.error.HTTPError as error:
            sys.exit(json.load(error)["message"])
        proof = answer.headers["Cakrawala-Proof"]
        self.proof = self.proof or proof
        if proof != self.proof:
            sys.exit("another program answers at this address")
        return answer

    def project(self, path: str, body=None):
        return self.ask(f"/api/at/{self.at}{path}", body)

    def changes(self, at=None):
        name = ""
        with self.ask("/api/changes" + (f"?at={at}" if at else "")) as answer:
            for line in answer:
                line = line.decode().rstrip("\r\n")
                if line.startswith("event: "):
                    name = line[7:]
                elif line.startswith("data: "):
                    yield name, json.loads(line[6:])


def lines(state: dict) -> dict[str, str]:
    said = {}
    for step in state["steps"]:
        grade = step["weight"]["words"] if step["weight"] else "unknown"
        now = step["standing"]
        said[step["name"]] = f"{step['name']:10} {step['kind']:7} {grade:8} {now['word']} {now['more']}".rstrip()
    return said


def main() -> None:
    core = Core(sys.argv[1])
    try:
        tabs = next(data for name, data in core.changes() if name == "tabs")
        core.at = tabs["tabs"][0]["at"]
        began, shown, is_asked, allowed = time.monotonic(), {}, False, None
        for name, data in core.changes(core.at):
            if name != "state":
                continue
            for step, line in lines(data).items() if data["steps"] else ():
                if shown.get(step) != line:
                    print(f"{time.monotonic() - began:5.1f} s  {line}")
            if data["steps"] is None:
                sys.exit(f"the project has mistakes: {data['mistakes']}")
            shown = lines(data)
            if question := data["question"]:
                # The state from before the yes can come once more.
                if question["id"] == allowed:
                    continue
                for row in question["rows"]:
                    print("  ", row["step"], "runs", *(word["text"] for word in row["words"]))
                for text in question["rest"]:
                    print("  ", *(word["text"] for word in text))
                if input("This project runs programs on your computer. Type yes to allow it: ") != "yes":
                    return
                allowed = question["id"]
                core.project("/allow", {"id": allowed})
            elif not is_asked:
                is_asked = True
                print("run:", json.load(core.project("/run", {})))
            elif all(step["standing"]["is"] in ("up_to_date", "data") for step in data["steps"]):
                break
        for step in data["steps"]:
            for result in step["results"]:
                at = f"/steps/{quote(step['name'])}"
                if result["shows"] == "rows":
                    rows = json.load(core.project(f"{at}/rows?result={quote(result['name'])}&from=0&most=3"))
                    print(step["name"], result["name"], json.dumps(rows, ensure_ascii=False)[:200])
                elif result["shows"] == "picture":
                    picture = core.project(f"{at}/image?result={quote(result['name'])}").read()
                    Path("chart.png").write_bytes(picture)
                    print(step["name"], result["name"], len(picture), "bytes, in chart.png")
    finally:
        core.process.terminate()
        core.process.wait()


main()
