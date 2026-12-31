#!/usr/bin/env python3
# Copyright 2026 David Pettersson
# SPDX-License-Identifier: Apache-2.0
"""Compares what two drumlin builds draw, to show what a change does to drawings.

Usage: scripts/compare.py <old-binary> <new-binary> [--count N] [--no-warnings]

Renders with both builds: every `.uml` file under tests/ and examples/, N
random diagrams spread over the five kinds and the three styles, and a
damaged copy of each random diagram, whose error message must match too.
The random diagrams are the same on every run. Lists every difference in
output, exit code or message, and exits 1 when there is one.

The golden test says whether the reviewed drawings hold. This says how far a
change reaches beyond them; a change meant to alter no drawing must show none.
"""
import argparse
import concurrent.futures
import os
import pathlib
import random
import shutil
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parent.parent
LABELS = ["go", "send order", "ok", "retry after 5 s", "price?", "a longer label here"]
NAMES = ["Orders", "Payment Gateway", "UI", "Inventory", "Mailer", "Audit Log", "Cache", "Auth", "Reports", "Catalogue", "Queue", "Fulfilment"]


def label(r, share):
    return f" : {r.choice(LABELS)}" if r.random() < share else ""


def pairs(r, count, links):
    seen = []
    for _ in range(links):
        pair = tuple(r.sample(range(count), 2))
        if pair not in seen:
            seen.append(pair)
    return seen


def boxes(r, count, declare, holds):
    """Declarations of `count` boxes n0.., some of them inside one another."""
    parents = [None] * count
    for n in range(1, count):
        if holds and r.random() < 0.3:
            parents[n] = r.choice([m for m in range(n) if m % 3 == 0])

    def lines(parent, indent):
        out = []
        for n in range(count):
            if parents[n] == parent:
                inside = lines(n, indent + "  ")
                head = f'{indent}{declare(n)}'
                out += [head + " {"] + inside + [indent + "}"] if inside else [head]
        return out

    def related(a, b):
        while b is not None:
            if a == b:
                return True
            b = parents[b]
        return False

    return lines(None, ""), lambda a, b: related(a, b) or related(b, a)


def direction(r):
    return r.choice([[], ["direction right"], ["direction down"]])


def box_kind(r, kind, words, arrows):
    count = r.randint(4, 12)
    declare = lambda n: f'{r.choice(words)} "{NAMES[n]}" as n{n}' if kind != "state" else f'state "{NAMES[n]}" as n{n}'
    declared, related = boxes(r, count, declare, r.random() < 0.5 and kind != "package")
    links = [
        f"n{a} {r.choice(arrows)} n{b}{label(r, 0.4) if kind != 'package' else ''}"
        for a, b in pairs(r, count, r.randint(count - 1, int(count * 1.8)))
        if not related(a, b)
    ]
    notes = [f"note n{r.randrange(count)}: remember this" for _ in range(r.randint(0, 2))]
    return [f"diagram {kind}"] + direction(r) + declared + links + notes


def component(r):
    lines = box_kind(r, "component", ["component"], ["-->", "..>", "--"])
    if r.random() < 0.5:
        lines += ["component Extra {", "  provides IOut", "  port p", "}", "component Taker { requires IOut }", "n0 --> Extra.p"]
    return lines


def package(r):
    return box_kind(r, "package", ["package", "class"], ["..>", "-->"])


def state(r):
    lines = box_kind(r, "state", ["state"], ["-->"])
    return lines + (["[*] --> n0"] if r.random() < 0.7 else [])


def sequence(r):
    count = r.randint(2, 5)

    def message():
        a, b = r.randrange(count), r.randrange(count)
        return f"p{a} {r.choice(['->', '->>'])} p{b} : {r.choice(LABELS)}"

    def block(depth):
        out = []
        for _ in range(r.randint(1, 4)):
            pick = r.random()
            if depth and pick < 0.2:
                out += [message() + " {"] + block(depth - 1) + ["return done", "}"]
            elif depth and pick < 0.3:
                out += ['alt "yes" {'] + block(depth - 1) + ['} else "no" {'] + block(depth - 1) + ["}"]
            elif depth and pick < 0.4:
                out += ['loop "each" {'] + block(depth - 1) + ["}"]
            elif pick < 0.5:
                out += [f"note over p{r.randrange(count)}: noted"]
            else:
                out += [message()]
        return out

    return ["diagram sequence"] + [f'participant "{NAMES[n]}" as p{n}' for n in range(count)] + block(2)


def activity(r):
    def block(depth):
        out = []
        for _ in range(r.randint(1, 3)):
            pick = r.random()
            if depth and pick < 0.2:
                out += [f'if "{r.choice(LABELS)}" {{'] + block(depth - 1) + ["} else {"] + block(depth - 1) + ["}"]
            elif depth and pick < 0.3:
                out += ["fork {"] + block(depth - 1) + ["} and {"] + block(depth - 1) + ["}"]
            elif depth and pick < 0.4:
                out += ['while "more" {'] + block(depth - 1) + ["}"]
            out += [f'action "{r.choice(LABELS)}"']
        return out

    return ["diagram activity", "start"] + block(3) + ["stop"]


KINDS = [component, package, state, sequence, activity]


def damaged(r, lines):
    """The diagram with one or two words lost, doubled, swapped or replaced."""
    out = list(lines)
    for _ in range(r.randint(1, 2)):
        at = r.randrange(len(out))
        words = out[at].split(" ")
        w = r.randrange(len(words))
        words[w : w + 1] = r.choice([[], [words[w]] * 2, ["{"], ["}"], ["nope"], ["@"], ["-->"], [","], ['"'], [":", "x"]])
        out[at] = " ".join(words)
    return out


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("old")
    parser.add_argument("new")
    parser.add_argument("--count", type=int, default=1500, help="how many random diagrams (default 1500)")
    parser.add_argument("--no-warnings", action="store_true", help="do not compare what a successful render prints on stderr")
    args = parser.parse_args()
    binaries = []
    for name in (args.old, args.new):
        found = shutil.which(name) or shutil.which(os.path.join(".", name))
        if not found:
            sys.exit(f"{name}: not an executable")
        binaries.append(os.path.abspath(found))

    def run(binary, path, style):
        command = [binary, "render", str(path)] + (["--style", style] if style else [])
        done = subprocess.run(command, capture_output=True, timeout=120)
        quiet = args.no_warnings and done.returncode == 0
        return done.returncode, done.stdout, b"" if quiet else done.stderr

    with tempfile.TemporaryDirectory() as tmp:
        cases = [(path, None) for folder in ("tests", "examples") for path in sorted((ROOT / folder).rglob("*.uml"))]
        for seed in range(args.count):
            r = random.Random(seed)
            make = KINDS[seed % len(KINDS)]
            lines = make(r)
            style = r.choice([None, None, "plain", "lettering"])
            for suffix, content in (("", lines), ("-damaged", damaged(r, lines))):
                path = pathlib.Path(tmp) / f"{make.__name__}-{seed}{suffix}.uml"
                path.write_text("\n".join(content) + "\n")
                cases.append((path, style))
        with concurrent.futures.ThreadPoolExecutor(os.cpu_count()) as pool:
            results = list(pool.map(lambda case: [run(binary, *case) for binary in binaries], cases))
        valid = sum(old[0] == 0 for old, _ in results)
        differ = [(path, old, new) for (path, _), (old, new) in zip(cases, results) if old != new]
        print(f"{len(cases)} sources ({valid} drawn, {len(cases) - valid} rejected), {len(differ)} differ")
        for path, old, new in differ:
            what = "drawing" if old[0] == new[0] == 0 and old[1] != new[1] else "message or exit code"
            print(f"  {path.name}: {what}")
            if what != "drawing":
                for side, result in (("old", old), ("new", new)):
                    print(f"    {side} {result[0]}: {result[2].decode(errors='replace').strip()[-200:]}")
        if differ:
            kept = pathlib.Path(tempfile.mkdtemp(prefix="drumlin-differ-"))
            for path, _, _ in differ:
                shutil.copy(path, kept)
            print(f"sources kept in {kept}")
    sys.exit(bool(differ))


if __name__ == "__main__":
    main()
