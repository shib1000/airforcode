"""Scope-local syntax measurements. No module from a scanned project is loaded."""

import ast
from hashlib import sha256
from io import StringIO
import tokenize

from .links import has_cases, references, test_module
from .rules import RULES, record

FUNCTIONS = (ast.FunctionDef, ast.AsyncFunctionDef)
LOOPS = (ast.For, ast.AsyncFor, ast.While)
TRYS = (ast.Try,) + ((ast.TryStar,) if hasattr(ast, "TryStar") else ())
MATCH = (ast.Match,) if hasattr(ast, "Match") else ()
CONTROLS = LOOPS + TRYS + MATCH + (ast.If, ast.With, ast.AsyncWith)
IGNORED_TOKENS = {tokenize.NL, tokenize.NEWLINE, tokenize.COMMENT, tokenize.ENDMARKER,
                  tokenize.INDENT, tokenize.DEDENT, tokenize.ENCODING}

# A small, intentionally conservative list. This is a review cue, not data-flow analysis.
EFFECTS = {"open", "input", "print", "exec", "eval", "os.remove", "os.unlink", "os.system",
           "os.rename", "os.replace", "shutil.rmtree", "shutil.move", "socket.socket",
           "sqlite3.connect", "urllib.request.urlopen"}
EFFECT_METHODS = {"write_text", "write_bytes", "unlink", "sendall", "commit", "mkdir"}
EFFECT_LIBRARIES = {"requests", "httpx", "subprocess"}


def string_statement(node):
    return (isinstance(node, ast.Expr) and isinstance(node.value, ast.Constant)
            and isinstance(node.value.value, str))


def source_lines(tree, source):
    """Count physical code lines, omitting comments and standalone string statements."""
    strings = {(node.lineno, node.end_lineno) for node in ast.walk(tree) if string_statement(node)}
    lines = set()
    for tok in tokenize.generate_tokens(StringIO(source).readline):
        if tok.type in IGNORED_TOKENS:
            continue
        if tok.type == tokenize.STRING and (tok.start[0], tok.end[0]) in strings:
            continue
        lines.update(range(tok.start[0], tok.end[0] + 1))
    return lines


def qualified_name(expr):
    if isinstance(expr, ast.Name):
        return expr.id
    if isinstance(expr, ast.Attribute):
        return (qualified_name(expr.value) + "." + expr.attr).lstrip(".")
    return ""


def external_calls(tree):
    calls = []
    for node in ast.walk(tree):
        if not isinstance(node, ast.Call):
            continue
        name = qualified_name(node.func)
        if (name in EFFECTS or name.split(".")[0] in EFFECT_LIBRARIES
                or name.split(".")[-1] in EFFECT_METHODS):
            calls.append(dict(line=node.lineno, name=name))
    return sorted(calls, key=lambda item: item["line"])


def terms(expr):
    if isinstance(expr, ast.BoolOp):
        return sum(terms(part) for part in expr.values)
    if isinstance(expr, ast.UnaryOp) and isinstance(expr.op, ast.Not):
        return terms(expr.operand)
    return 1


def parameters(node):
    args = node.args
    result = args.posonlyargs + args.args
    if result and result[0].arg in ("self", "cls"):
        result = result[1:]
    return result + args.kwonlyargs + [p for p in (args.vararg, args.kwarg) if p]


def decisions(node):
    if isinstance(node, ast.BoolOp):
        return len(node.values) - 1
    if isinstance(node, ast.comprehension):
        return 1 + len(node.ifs)
    if isinstance(node, MATCH):
        return sum(1 for case in node.cases if case.guard or
                   not isinstance(case.pattern, ast.MatchAs) or case.pattern.pattern is not None)
    return int(isinstance(node, LOOPS + (ast.If, ast.IfExp, ast.ExceptHandler)))


class Scope(ast.NodeVisitor):
    """Analyze one module, class body or function. Queue child scopes separately."""

    def __init__(self, name, line):
        self.name = name
        self.line = line
        self.children = []
        self.depth = 0
        self.peak = (0, line)
        self.condition = (0, line)
        self.complexity = 1
        self.regions = []

    def visit(self, node):
        if isinstance(node, FUNCTIONS + (ast.ClassDef,)):
            self.children.append(node)
            return
        self.complexity += decisions(node)
        if isinstance(node, (ast.If, ast.While, ast.IfExp, ast.Assert)):
            self.check_condition(node.test)
        if isinstance(node, ast.comprehension):
            for test in node.ifs:
                self.check_condition(test)
        if isinstance(node, CONTROLS):
            self.control(node)
        else:
            self.generic_visit(node)

    def check_condition(self, expr):
        size = terms(expr)
        if size > self.condition[0]:
            self.condition = (size, expr.lineno)

    def control(self, node):
        self.depth += 1
        if self.depth == 1:
            self.regions.append(False)
        elif self.depth == 2:
            self.regions[-1] = True
        if self.depth > self.peak[0]:
            self.peak = self.depth, node.lineno
        for child in ast.iter_child_nodes(node):
            # Python represents elif as a second If at the same indentation.
            flat = (isinstance(node, ast.If) and isinstance(child, ast.If)
                    and child.col_offset == node.col_offset)
            self.depth -= int(flat)
            self.visit(child)
            self.depth += int(flat)
        self.depth -= 1

    def finish(self, file):
        record(file, "depth", self.peak, self.name)
        record(file, "condition", self.condition, self.name)
        record(file, "branches", (self.complexity, self.line), self.name)
        record(file, "regions", (sum(self.regions), self.line), self.name)


def function_metrics(file, node, scope, lines, bodies):
    params = parameters(node)
    file["functions"] += 1
    if node.returns and all(param.annotation for param in params):
        file["annotated"] += 1
    record(file, "parameters", (len(params), node.lineno), scope)
    local_lines = {n for n in range(node.lineno, node.end_lineno + 1) if n in lines}
    record(file, "length", (len(local_lines), node.lineno), scope)
    index_body(file, node, scope, local_lines, bodies)


def index_body(file, node, scope, local_lines, bodies):
    body = [stmt for stmt in node.body if not string_statement(stmt)]
    if not body:
        return
    size = sum(n >= body[0].lineno for n in local_lines)
    if size >= RULES["duplicate"].threshold:
        key = sha256(ast.dump(ast.Module(body=body, type_ignores=[])).encode()).digest()
        bodies[key].append((file, scope, node.lineno, size))


def analyze_python(path, source, local, tests):
    tree = ast.parse(source, filename=path)
    # Compilation catches out-of-scope return, break and nonlocal statements.
    # The resulting code object is discarded, never executed.
    compile(tree, path, "exec", dont_inherit=True)
    refs = references(path, tree)
    if test_module(path):
        if has_cases(tree):
            tests[path] = refs
        return
    return inspect_tree(path, tree, source, local), refs


def inspect_tree(path, tree, source, bodies):
    lines = source_lines(tree, source)
    file = dict(path=path, sloc=len(lines), functions=0, annotated=0, effects=external_calls(tree),
                imports=[], dependents=[], findings=[], tests=[], coverage=None)
    pending = [(tree, "<module>")]
    while pending:
        node, name = pending.pop()
        scope = Scope(name, getattr(node, "lineno", 1))
        if isinstance(node, FUNCTIONS):
            function_metrics(file, node, name, lines, bodies)
        for statement in node.body:
            scope.visit(statement)
        scope.finish(file)
        prefix = "" if node is tree else name + "."
        pending.extend((child, prefix + child.name) for child in scope.children)
    return file


def find_duplicates(bodies):
    for group in bodies.values():
        if len(group) < 2:
            continue
        for index, (file, name, line, size) in enumerate(group):
            other, _, other_line, _ = group[0 if index else 1]
            record(file, "duplicate", (size, line), name, "%s:%d" % (other["path"], other_line))
