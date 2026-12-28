"""Reference encoder and conformance checks for the collaboration wire contract."""
import hashlib
import json
from pathlib import Path


def reject(*_):
    raise ValueError("invalid_json")


def parse_integer(token):
    number = int(token)
    if token == "-0" or abs(number) > 9_007_199_254_740_991:
        reject()
    return number


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            reject()
        result[key] = value
    return result


def canonical(value, depth=0):
    if depth > 64:
        reject()
    if isinstance(value, dict):
        keys = sorted(value, key=lambda key: key.encode("utf-16-be"))
        pairs = (canonical(key, depth + 1) + ":" + canonical(value[key], depth + 1) for key in keys)
        return "{" + ",".join(pairs) + "}"
    if isinstance(value, list):
        return "[" + ",".join(canonical(item, depth + 1) for item in value) + "]"
    if isinstance(value, str):
        value.encode("utf-8", errors="strict")
    elif value is not None and not isinstance(value, (bool, int)):
        reject()
    elif isinstance(value, int) and abs(value) > 9_007_199_254_740_991:
        reject()
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"))


def encode_wire(source):
    if len(source.encode("utf-8")) > 300_000:
        reject()
    value = json.loads(source, parse_int=parse_integer, parse_float=reject,
                       parse_constant=reject, object_pairs_hook=unique_object)
    return canonical(value)


def digest(text):
    return "sha256:" + hashlib.sha256(text.encode("utf-8")).hexdigest()


def verify():
    vectors = json.loads(Path(__file__).with_name("vectors.json").read_text(encoding="utf-8"))
    for case in vectors["valid"]:
        text = encode_wire(case["json"])
        assert text == case["canonical"] and digest(text) == case["digest"], case["id"]
    for case in vectors["invalid"]:
        try:
            encode_wire(case["json"])
        except ValueError:
            continue
        raise AssertionError(case["id"])
    for case in vectors["documents"]:
        assert digest(case["content"]) == case["digest"], case["id"]
    for case in vectors["requests"]:
        command = case["command"]
        text = canonical({"purpose": case["purpose"], "authority": case["authority"], "command": command})
        assert text == case["canonical"] and digest(text) == case["digest"], case["id"]
        ref = command.get("workflow_ref", command.get("project_ref"))
        scope = [case["authority"]["owner_id"], ref["store_id"], ref["project_id"], command["operation_id"]]
        assert canonical(scope) == case["operation_key"], case["id"]
    print("PASS canonical JSON, invalid inputs, content digests, request digests and scoped operation keys")


if __name__ == "__main__":
    verify()
