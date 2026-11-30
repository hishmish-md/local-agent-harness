"""Strictly decode the bounded, redacted Build 23 observation format."""

from collections.abc import Callable
from dataclasses import dataclass
import json
from pathlib import Path
import re
from typing import TypeVar

SEATS = ("seat-a", "seat-b", "seat-c", "seat-d")
LANDMARKS = ("crew_roster", "selected_run", "stop_control", "receipt_panel")
ORIGINS = ("physical_input", "accessibility_action", "programmatic_command")
MODES = ("synthetic", "native")
ROLES = ("canonical", "candidate")


class Invalid(ValueError):
    """Invalid input with no supplied values in the exception."""


def read(path: Path, limit: int) -> bytes:
    if not path.is_file():
        raise Invalid
    with path.open("rb") as stream:
        data = stream.read(limit + 1)
    if len(data) > limit:
        raise Invalid
    return data


def pairs(items: list[tuple[str, object]]) -> dict[str, object]:
    data = dict(items)
    if len(data) != len(items):
        raise Invalid
    return data


def forbidden(_text: str) -> object:
    raise Invalid


def load(path: Path) -> object:
    return json.loads(
        read(path, 65536).decode("utf-8"),
        object_pairs_hook=pairs,
        parse_constant=forbidden,
        parse_float=forbidden,
    )


def obj(value: object, fields: str) -> dict[str, object]:
    if not isinstance(value, dict) or value.keys() != set(fields.split()):
        raise Invalid
    return value


def word(value: object, choices: tuple[str, ...]) -> str:
    if not isinstance(value, str) or value not in choices:
        raise Invalid
    return value


def token(value: object) -> str:
    if (
        not isinstance(value, str)
        or re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]{0,47}", value) is None
    ):
        raise Invalid
    return value


def digest(value: object) -> str:
    if not isinstance(value, str) or re.fullmatch(r"[a-f0-9]{64}", value) is None:
        raise Invalid
    return value


def integer(value: object, low: int = 0, high: int = 86_400_000) -> int:
    if type(value) is not int or not low <= value <= high:
        raise Invalid
    return value


T = TypeVar("T")


def optional(value: object, parse: Callable[[object], T]) -> T | None:
    return None if value is None else parse(value)


def array(value: object, parse: Callable[[object], T], limit: int) -> tuple[T, ...]:
    if not isinstance(value, list) or len(value) > limit:
        raise Invalid
    return tuple(parse(entry) for entry in value)


def seat(value: object) -> str:
    return word(value, SEATS)


def landmarks(value: object) -> tuple[str, ...]:
    result = array(value, lambda item: word(item, LANDMARKS), len(LANDMARKS))
    if len(set(result)) != len(result):
        raise Invalid
    return result


@dataclass(frozen=True)
class Policy:
    mode: str
    canonical: str
    candidate: str
    origin: str
    landmarks: tuple[str, ...]
    journey: tuple[str, ...]
    min_wait: int
    shared_updates: tuple[str, ...]


def policy(value: object) -> Policy:
    r = obj(
        value,
        "schema mode canonical_sha256 candidate_sha256 input_origin landmarks journey min_wait_ms shared_updates",
    )
    word(r["schema"], ("visible-crew-policy.v1",))
    journey = array(r["journey"], seat, 8)
    if set(journey) != set(SEATS) or any(a == b for a, b in zip(journey, journey[1:])):
        raise Invalid
    approved = landmarks(r["landmarks"])
    shared = array(r["shared_updates"], token, 8)
    if set(approved) != set(LANDMARKS) or len(set(shared)) != len(shared):
        raise Invalid
    origin = word(r["input_origin"], ORIGINS)
    mode = word(r["mode"], MODES)
    if mode == "synthetic" and origin != "programmatic_command":
        raise Invalid
    return Policy(
        mode,
        digest(r["canonical_sha256"]),
        digest(r["candidate_sha256"]),
        origin,
        approved,
        journey,
        integer(r["min_wait_ms"], 1),
        shared,
    )


@dataclass(frozen=True)
class History:
    run: str
    private: str


def history(value: object) -> History:
    r = obj(value, "run private_sha256")
    return History(token(r["run"]), digest(r["private_sha256"]))


@dataclass(frozen=True)
class Snapshot:
    time: int
    selected: str
    histories: dict[str, History]
    shared: str


def snapshot(value: object) -> Snapshot:
    r = obj(value, "at_ms selected histories shared_sha256")
    histories = obj(r["histories"], " ".join(SEATS))
    return Snapshot(
        integer(r["at_ms"]),
        seat(r["selected"]),
        {key: history(entry) for key, entry in histories.items()},
        digest(r["shared_sha256"]),
    )


@dataclass(frozen=True)
class Switch:
    before: Snapshot
    after: Snapshot
    shared_update: str | None


def switch(value: object) -> Switch:
    r = obj(value, "before after shared_update")
    return Switch(
        snapshot(r["before"]), snapshot(r["after"]), optional(r["shared_update"], token)
    )


@dataclass(frozen=True)
class Scope:
    seat: str
    run: str


def scope(r: dict[str, object]) -> Scope:
    return Scope(seat(r["seat"]), token(r["run"]))


@dataclass(frozen=True)
class Timed:
    scope: Scope
    requested: int
    through: int
    stop: str


def timed(value: object) -> Timed:
    r = obj(value, "source seat run requested_ms through_ms stop")
    word(r["source"], ("timed_observation",))
    return Timed(
        scope(r),
        integer(r["requested_ms"]),
        integer(r["through_ms"]),
        word(r["stop"], ("unconfirmed", "confirmed")),
    )


@dataclass(frozen=True)
class Attempt:
    scope: Scope
    requested: int
    observed: int
    request: int
    ack: int


def attempt(value: object) -> Attempt:
    r = obj(value, "source seat run requested_ms observed_ms request_seq ack_seq")
    word(r["source"], ("raw_events",))
    return Attempt(
        scope(r),
        integer(r["requested_ms"]),
        integer(r["observed_ms"]),
        seq(r["request_seq"]),
        seq(r["ack_seq"]),
    )


def seq(value: object) -> int:
    return integer(value, 1, 2**32 - 1)


@dataclass(frozen=True)
class ConfirmedLoss:
    scope: Scope
    ack_time: int
    loss_time: int
    request: int
    ack: int
    loss: int


def confirmed_loss(value: object) -> ConfirmedLoss:
    r = obj(value, "source seat run ack_ms loss_ms request_seq ack_seq loss_seq")
    word(r["source"], ("raw_events",))
    return ConfirmedLoss(
        scope(r),
        integer(r["ack_ms"]),
        integer(r["loss_ms"]),
        seq(r["request_seq"]),
        seq(r["ack_seq"]),
        seq(r["loss_seq"]),
    )


@dataclass(frozen=True)
class Reopened:
    scope: Scope
    saved_time: int
    reopened_time: int
    writer: str
    reader: str
    saved: str
    reopened: str
    read_only: bool


def reopened(value: object) -> Reopened:
    r = obj(
        value,
        "source seat run saved_ms reopened_ms writer reader saved_sha256 reopened_sha256 read_only",
    )
    word(r["source"], ("saved_file_reopen",))
    flag = r["read_only"]
    if not isinstance(flag, bool):
        raise Invalid
    return Reopened(
        scope(r),
        integer(r["saved_ms"]),
        integer(r["reopened_ms"]),
        token(r["writer"]),
        token(r["reader"]),
        digest(r["saved_sha256"]),
        digest(r["reopened_sha256"]),
        flag,
    )


@dataclass(frozen=True)
class Capture:
    role: str
    sha: str
    id: str
    mode: str
    origin: str
    surface: str
    landmarks: tuple[str, ...] | None
    switches: tuple[Switch, ...]
    raw: str | None
    timed: Timed | None
    stale_ack: Attempt | None
    confirmed_loss: ConfirmedLoss | None
    reopened: Reopened | None


def capture(value: object) -> Capture:
    r = obj(
        value,
        "schema role package_sha256 capture_id mode input_origin surface landmarks transitions raw_sha256 timed stale_ack confirmed_loss reopened",
    )
    word(r["schema"], ("visible-crew-observation.v1",))
    mode, origin = word(r["mode"], MODES), word(r["input_origin"], ORIGINS)
    if mode == "synthetic" and origin != "programmatic_command":
        raise Invalid
    capture_id = token(r["capture_id"])
    if mode == "native" and capture_id.startswith("fixture-"):
        raise Invalid
    return Capture(
        word(r["role"], ROLES),
        digest(r["package_sha256"]),
        capture_id,
        mode,
        origin,
        word(r["surface"], ("build23_crew", "diagnostic")),
        optional(r["landmarks"], landmarks),
        array(r["transitions"], switch, 7),
        optional(r["raw_sha256"], digest),
        optional(r["timed"], timed),
        optional(r["stale_ack"], attempt),
        optional(r["confirmed_loss"], confirmed_loss),
        optional(r["reopened"], reopened),
    )
