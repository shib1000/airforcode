"""Structural measurements over JavaScript, TypeScript and Go syntax trees."""

from hashlib import sha256

from .parsers import field, line, source_lines, text, tokens
from .review import review
from .rules import RULES, record

FUNCTIONS = {
    "function_declaration", "function_expression", "arrow_function", "method_definition",
    "generator_function_declaration", "generator_function", "method_declaration", "func_literal",
}
LOOPS = {"for_statement", "for_in_statement", "while_statement", "do_statement"}
DECISIONS = LOOPS | {"if_statement", "ternary_expression", "catch_clause", "switch_case",
                     "expression_case", "type_case", "communication_case"}
CONTROLS = LOOPS | {"if_statement", "switch_statement", "try_statement", "expression_switch_statement",
                    "type_switch_statement", "select_statement"}


def logical(node):
    return node.type == "binary_expression" and text(field(node, "operator")) in ("&&", "||")


def terms(node):
    if logical(node):
        return terms(field(node, "left")) + terms(field(node, "right"))
    if node.type in ("parenthesized_expression", "unary_expression"):
        return terms(node.named_children[-1])
    return 1


def condition(node):
    if node.type == "for_statement":
        # Go's condition-only loop has an unnamed first child.
        if not field(node, "condition") and node.named_child_count > 1:
            head = node.named_children[0]
            if head.type == "for_clause":
                return field(head, "condition")
            return head
    return field(node, "condition")


def function_name(node):
    direct = field(node, "name")
    if direct:
        return text(direct)
    parent = node.parent
    assigned = field(parent, "name") or field(parent, "key") or field(parent, "left")
    if assigned and assigned.type in ("identifier", "property_identifier", "field_identifier"):
        return text(assigned)
    if assigned and assigned.type == "member_expression":
        return text(field(assigned, "property"))
    return f"<anonymous@{line(node)}>"


def signature(node, language):
    group = field(node, "parameters")
    params = [p for p in group.named_children if p.type != "comment"] if group else []
    if language == "Go":
        return sum(max(1, len(p.children_by_field_name("name"))) for p in params), True
    if field(node, "parameter"):
        return 1, False
    typed = bool(field(node, "return_type")) and all(field(p, "type") for p in params)
    return len(params), typed


def body_key(body, language):
    digest = sha256()
    for item in tokens(body):
        digest.update(item.type.encode() + b"\0" + item.text + b"\0")
    return language, digest.digest()


def add_function(file, node, scope, lines, bodies):
    size, annotated = signature(node, file["language"])
    file["functions"] += 1
    file["annotated"] += int(annotated)
    record(file, "parameters", (size, line(node)), scope)
    length = sum(n in lines for n in range(line(node), node.end_point.row + 2))
    record(file, "length", (length, line(node)), scope)
    body = field(node, "body")
    if body and length >= RULES["duplicate"].threshold:
        size = len(source_lines(body))
        if size >= RULES["duplicate"].threshold:
            key = body_key(body, file["language"])
            bodies[key].append((file, scope, line(node), size))


def is_alternative(node):
    if node.type != "if_statement":
        return False
    parent = node.parent
    return (parent.type == "else_clause" or
            (parent.type == "if_statement" and field(parent, "alternative") == node))


class Scope:
    def __init__(self, file, node, name):
        self.file = file
        self.name = name
        self.start = line(node)
        self.complexity = 1
        self.peak = (0, self.start)
        self.condition = (0, self.start)
        self.regions = []
        self.children = []

    def control(self, node, depth):
        depth += 1
        if depth == 1:
            self.regions.append(False)
        elif depth == 2:
            self.regions[-1] = True
        if depth > self.peak[0]:
            self.peak = depth, line(node)
        return depth

    def check_condition(self, node):
        if node.type in LOOPS or node.type in ("if_statement", "ternary_expression"):
            test = condition(node)
            if test and (size := terms(test)) > self.condition[0]:
                self.condition = size, line(test)

    def visit(self, node, depth=0):
        if node.type in FUNCTIONS:
            if field(node, "body"):
                self.children.append(node)
            return
        review(self.file, node)
        if node.type in DECISIONS or logical(node):
            self.complexity += 1
        if node.type in CONTROLS and not is_alternative(node):
            depth = self.control(node, depth)
        self.check_condition(node)
        for child in node.named_children:
            self.visit(child, depth)

    def finish(self):
        record(self.file, "depth", self.peak, self.name)
        record(self.file, "condition", self.condition, self.name)
        record(self.file, "branches", (self.complexity, self.start), self.name)
        record(self.file, "regions", (sum(self.regions), self.start), self.name)


def inspect_tree(path, language, tree, bodies):
    lines = source_lines(tree)
    file = dict(path=path, language=language, sloc=len(lines), functions=0, annotated=0,
                effects=[], checks=[], imports=[], dependents=[], findings=[], tests=[], coverage=None)
    pending = [(tree, "<module>")]
    while pending:
        node, name = pending.pop()
        scope = Scope(file, node, name)
        if node is tree:
            scope.visit(node)
        else:
            add_function(file, node, name, lines, bodies)
            scope.visit(field(node, "body"))
        scope.finish()
        prefix = "" if node is tree else name + "."
        pending.extend((child, prefix + function_name(child)) for child in scope.children)
    for key in ("checks", "effects"):
        file[key].sort(key=lambda item: item["line"])
    return file
