"""Tree-sitter bindings are loaded only for files that need them."""

from functools import lru_cache
from pathlib import PurePosixPath

from .discovery import language_of


@lru_cache(maxsize=4)
def grammar(name):
    try:
        from tree_sitter import Language
        if name == "Go":
            from tree_sitter_go import language
        elif name == "JavaScript":
            from tree_sitter_javascript import language
        elif name == "TSX":
            from tree_sitter_typescript import language_tsx as language
        else:
            from tree_sitter_typescript import language_typescript as language
        return Language(language())
    except ImportError as exc:
        raise ValueError(f"{name} parser unavailable. Run make setup and use ./airforcode.") from exc


def parse(path, source):
    name = "TSX" if path.lower().endswith(".tsx") else language_of(path)
    lang = grammar(name)
    from tree_sitter import Parser
    root = Parser(lang).parse(source.encode("utf-8")).root_node
    if root.has_error:
        offender = root
        while not (offender.is_error or offender.is_missing):
            child = next((n for n in offender.children if n.has_error), None)
            if child is None:
                break
            offender = child
        raise ValueError(f"Line {line(offender)}: {name} syntax could not be parsed")
    return root


def text(node):
    return node.text.decode("utf-8") if node is not None else ""


def field(node, key):
    return node.child_by_field_name(key)


def line(node):
    return node.start_point.row + 1


def nodes(root):
    stack = [root]
    while stack:
        node = stack.pop()
        yield node
        stack.extend(reversed(node.named_children))


def tokens(root):
    """Walk leaf tokens, including punctuation and excluding comments."""
    stack = [root]
    while stack:
        node = stack.pop()
        if node.type in ("comment", "hash_bang_line"):
            continue
        if node.child_count:
            stack.extend(reversed(node.children))
        elif node.end_byte > node.start_byte:
            yield node


def source_lines(root):
    result = set()
    for token in tokens(root):
        result.update(range(line(token), token.end_point.row + 2))
    return result


def test_path(path):
    parts = PurePosixPath(path)
    if language_of(path) == "Go":
        return path.endswith("_test.go")
    return (any(name in {"test", "tests", "__tests__", "spec"} for name in parts.parts[:-1])
            or parts.stem.endswith((".test", ".spec")) or parts.stem in ("test", "spec"))


def has_tests(root):
    if root.type == "source_file":
        return any(n.type == "function_declaration" and text(field(n, "name")).startswith("Test")
                   for n in root.named_children)
    for node in nodes(root):
        if node.type == "call_expression":
            callee = text(field(node, "function")).split(".")
            if any(part in ("test", "it", "specify") for part in callee):
                return True
    return False


def module_refs(root):
    """Return literal module imports, including re-exports and CommonJS."""
    refs = []
    for node in nodes(root):
        value = None
        if node.type in ("import_statement", "export_statement", "import_require_clause"):
            value = field(node, "source")
        elif node.type == "import_spec":
            value = field(node, "path")
        elif node.type == "call_expression" and text(field(node, "function")) in ("require", "import"):
            args = field(node, "arguments")
            if args and args.named_child_count and args.named_child(0).type == "string":
                value = args.named_child(0)
        if value:
            refs.append((text(value)[1:-1], line(node)))
    return refs
