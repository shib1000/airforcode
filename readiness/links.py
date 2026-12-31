"""Resolve local imports and test references without loading the target package."""

import ast
from collections import defaultdict
from pathlib import PurePosixPath

from .rules import record


def module_name(path):
    parts = list(PurePosixPath(path).with_suffix("").parts)
    if parts[0] == "src" and len(parts) > 1:
        parts.pop(0)
    if parts[-1] == "__init__":
        parts.pop()
    return ".".join(parts)


def from_imports(node, package):
    if node.level > len(package):
        return
    prefix = package[:len(package) - node.level + 1] if node.level else []
    base = ".".join(prefix + ([node.module] if node.module else []))
    if base and node.module:
        yield base, node.lineno
    for item in node.names:
        yield base + "." + item.name, node.lineno


def references(path, tree):
    package = module_name(path).split(".")
    if PurePosixPath(path).name != "__init__.py":
        package.pop()
    result = []
    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            result.extend((item.name, node.lineno) for item in node.names)
        elif isinstance(node, ast.ImportFrom):
            result.extend(from_imports(node, package))
    return sorted(result, key=lambda pair: pair[1])


def test_module(path):
    parts = PurePosixPath(path)
    return (any(piece in {"test", "tests", "testing"} for piece in parts.parts[:-1])
            or parts.stem.startswith("test_") or parts.stem.endswith("_test")
            or parts.stem in ("test", "tests", "conftest"))


def has_cases(tree):
    return any(isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef))
               and node.name.startswith("test") for node in ast.walk(tree))


def resolve(refs, modules):
    """First line for each dependency. Leave ambiguous module names unresolved."""
    result = {}
    for name, line in refs:
        paths = modules.get(name)
        if paths and len(paths) == 1:
            result.setdefault(paths[0], line)
    return result


def finishing_order(graph):
    seen, order = set(), []
    for root in graph:
        stack = [(root, False)]
        while stack:
            node, exiting = stack.pop()
            if exiting:
                order.append(node)
            elif node not in seen:
                seen.add(node)
                stack.append((node, True))
                stack.extend((item, False) for item in graph[node])
    return order


def components(graph, reverse):
    """Iterative Kosaraju traversal avoids stack limits on long import chains."""
    seen = set(graph)
    for root in reversed(finishing_order(graph)):
        if root not in seen:
            continue
        group = {root}
        seen.remove(root)
        pending = [root]
        while pending:
            neighbors = seen.intersection(reverse[pending.pop()])
            seen.difference_update(neighbors)
            group.update(neighbors)
            pending.extend(neighbors)
        yield group


def mark_cycles(files, graph, reverse):
    for group in components(graph, reverse):
        if len(group) < 2:
            continue
        for path in group:
            line, peer = min((line, dest) for dest, line in graph[path].items() if dest in group)
            record(files[path], "cycle", (len(group), line), "<module>", peer)


def link_tests(files, tests, modules):
    stems = defaultdict(list)
    for path in files:
        stems[PurePosixPath(path).stem].append(path)
    for path, refs in tests.items():
        stem = PurePosixPath(path).stem.removeprefix("test_").removesuffix("_test")
        matches = set(resolve(refs, modules))
        if len(stems[stem]) == 1:
            matches.update(stems[stem])
        for match in matches:
            files[match]["tests"].append(path)


def module_index(files, project):
    modules = defaultdict(list)
    for path in files:
        name = module_name(path)
        if name:
            modules[name].append(path)
        if "__init__.py" in files:
            modules[project + ("." + name if name else "")].append(path)
    return modules


def connect(files, imports, tests, project):
    modules = module_index(files, project)
    graph = {}
    reverse = {path: [] for path in files}
    for path, file in files.items():
        edges = resolve(imports[path], modules)
        edges.pop(path, None)
        graph[path] = edges
        file["imports"] = sorted(edges)
        for target in edges:
            reverse[target].append(path)
    for path, file in files.items():
        file["dependents"] = sorted(reverse[path])
    mark_cycles(files, graph, reverse)
    link_tests(files, tests, modules)
