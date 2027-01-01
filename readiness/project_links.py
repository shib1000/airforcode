"""Local web modules and Go packages. Resolve only paths in the scan inventory."""

from collections import defaultdict
from pathlib import PurePosixPath
from posixpath import dirname, join, normpath, splitext
import re

from .discovery import EXTENSIONS, read_source, language_of
from .links import components, connect, mark_cycles
from .rules import record

WEB = {"JavaScript", "TypeScript"}
SUFFIXES = tuple(ext for ext, lang in EXTENSIONS.items() if lang in WEB)
SUBSTITUTIONS = {".js": (".ts", ".tsx"), ".jsx": (".tsx",), ".mjs": (".mts",), ".cjs": (".cts",)}


def module_definition(path):
    for line in read_source(path).splitlines():
        match = re.match(r'^\s*module\s+"?([^\s"]+)', line)
        if match:
            return match.group(1)
    raise ValueError("Missing module directive in go.mod")


def go_name(path, modules):
    directory = dirname(path)
    while True:
        if directory in modules:
            return join(modules[directory], path[len(directory):].lstrip("/"))
        if not directory:
            return None
        directory = dirname(directory)


def candidates(base):
    yield base
    stem, suffix = splitext(base)
    for ext in SUBSTITUTIONS.get(suffix, ()):
        yield stem + ext
    for path in (base, join(base, "index")):
        for ext in SUFFIXES:
            yield path + ext


def web_edges(path, refs, files):
    edges = {}
    for name, line in refs:
        if not name.startswith(("./", "../")):
            continue
        base = normpath(join(dirname(path), name))
        dest = next((p for p in candidates(base) if p in files), None)
        if dest and dest != path:
            edges.setdefault(dest, line)
    return edges


def reverse_graph(graph):
    reverse = {path: [] for path in graph}
    for path, edges in graph.items():
        for target in edges:
            reverse[target].append(path)
    return reverse


def fill_edges(files, graph):
    reverse = reverse_graph(graph)
    for path, file in files.items():
        file["imports"] = sorted(graph[path])
        file["dependents"] = sorted(reverse[path])
    return reverse


def web_subject(path):
    return re.sub(r"\.(test|spec)$", "", PurePosixPath(path).stem)


def imports_from(entry, graph):
    seen, pending = set(), [entry]
    while pending:
        node = pending.pop()
        if node not in seen:
            seen.add(node)
            pending.extend(graph[node])
    return seen


def web_matches(files, matches, names, test, indirect):
    if len(names) != 1:
        return matches
    target = names[0]
    if not matches:
        return {target}
    if target not in matches and files[target]["functions"]:
        for entry in matches:
            if PurePosixPath(entry).stem == "index":
                indirect[entry].append((target, test))
    return matches


def attach_indirect_tests(files, graph, indirect):
    for entry, candidates in indirect.items():
        reachable = imports_from(entry, graph)
        for target, path in candidates:
            if target in reachable:
                files[target].setdefault("indirectTests", []).append(path)


def connect_web(files, refs, tests):
    graph = {path: web_edges(path, refs[path], files) for path in files}
    mark_cycles(files, graph, fill_edges(files, graph))
    stems = defaultdict(list)
    for path in files:
        stems[PurePosixPath(path).stem].append(path)
    indirect = defaultdict(list)
    for test, test_refs in tests.items():
        matches = set(web_edges(test, test_refs, files))
        names = stems[web_subject(test)]
        for match in web_matches(files, matches, names, test, indirect):
            files[match]["tests"].append(test)
    attach_indirect_tests(files, graph, indirect)
    order_web_tests(files)


def order_web_tests(files):
    for path, file in files.items():
        stem = PurePosixPath(path).stem
        file["tests"].sort(key=lambda test: (web_subject(test) != stem, test))
        if "indirectTests" in file:
            file["indirectTests"] = sorted(set(file["indirectTests"]))


def go_packages(files, modules):
    packages = defaultdict(list)
    for path in files:
        name = go_name(path, modules)
        if name:
            packages[dirname(name)].append(path)
    return packages


def package_cycles(files, graph):
    # Go imports packages. Different files can supply the edges of a cycle.
    grouped = {dirname(path): set() for path in files}
    for path, paths in graph.items():
        grouped[dirname(path)].update(map(dirname, paths))
    cycles = {}
    for group in components(grouped, reverse_graph(grouped)):
        if len(group) > 1:
            cycles.update((directory, group) for directory in group)
    return cycles


def go_cycles(files, graph):
    cycles = package_cycles(files, graph)
    for path, edges in graph.items():
        group = cycles.get(dirname(path), set())
        peers = [(line, dest) for dest, line in edges.items() if dirname(dest) in group]
        if peers:
            line, peer = min(peers)
            record(files[path], "cycle", (len(group), line), "<package>", peer)


def package_edges(path, refs, packages):
    result = {}
    for name, line in refs:
        for dest in packages.get(name, []):
            if dirname(dest) != dirname(path):
                result.setdefault(dest, line)
    return result


def connect_go(files, refs, tests, modules):
    packages = go_packages(files, modules)
    graph = {path: package_edges(path, refs[path], packages) for path in files}
    fill_edges(files, graph)
    go_cycles(files, graph)
    for path in tests:
        candidate = path.removesuffix("_test.go") + ".go"
        if candidate in files:
            files[candidate]["tests"].append(path)


def connect_all(files, refs, tests, project, modules):

    def subset(items, languages):
        return {k: v for k, v in items.items() if language_of(k) in languages}

    connect(subset(files, {"Python"}), refs, subset(tests, {"Python"}), project)
    connect_web(subset(files, WEB), refs, subset(tests, WEB))
    connect_go(subset(files, {"Go"}), refs, subset(tests, {"Go"}), modules)
