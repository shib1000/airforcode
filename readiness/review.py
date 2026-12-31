"""Language-specific review prompts. These affect oversight, never structure scores."""

from .parsers import field, line, text

JS_IO = {"fetch", "alert", "eval", "sendBeacon", "require('fs').writeFile"}
JS_LIBS = {"fs", "axios", "http", "https", "child_process", "localStorage", "sessionStorage"}
GO_IO = {"fmt.Print", "fmt.Println", "fmt.Printf", "panic", "os.Exit", "log.Fatal"}
GO_LIBS = {"os", "http", "sql", "exec", "net", "ioutil"}


def note(file, node, title, action):
    file["checks"].append(dict(line=line(node), title=title, action=action))


def async_callback(call):
    args = field(call, "arguments")
    if not args:
        return False
    callbacks = [n for n in args.named_children if n.type in ("arrow_function", "function_expression")]
    return any(fn.children[0].type == "async" for fn in callbacks)


def check_executor(file, node):
    if node.type == "new_expression" and text(field(node, "constructor")) == "Promise":
        if async_callback(node):
            note(file, node, "Async Promise executor",
                 "Check rejected awaits. A Promise constructor ignores the executor’s return value.")


def javascript_check(file, node):
    if node.type != "call_expression":
        check_executor(file, node)
        return
    name = text(field(node, "function"))
    if name.endswith(".forEach") and async_callback(node):
        note(file, node, "Async forEach callback",
             "Check completion order and rejection handling. Use an awaited loop or Promise.all when appropriate.")
    if name.endswith(".then") and node.parent.type == "expression_statement":
        if field(node, "arguments").named_child_count < 2:
            note(file, node, "Unobserved promise chain",
                 "Check how rejection reaches the caller. Return, await or handle the promise explicitly.")


def go_check(file, node):
    if node.type == "go_statement":
        note(file, node, "Goroutine lifecycle",
             "Identify who cancels and waits for this goroutine. Test early return and shutdown.")
    if node.type in ("assignment_statement", "short_var_declaration"):
        left = field(node, "left").named_children
        right = field(node, "right").named_children
        discarded = left and text(left[-1]) == "_"
        single_call = len(right) == 1 and right[0].type == "call_expression"
        if discarded and single_call:
            note(file, node, "Discarded call result",
                 "Check whether the discarded final result is an error. Handle or document it explicitly.")


def review(file, node):
    go = file["language"] == "Go"
    if go:
        go_check(file, node)
    else:
        javascript_check(file, node)
    if node.type != "call_expression":
        return
    name = text(field(node, "function"))
    direct, libraries = (GO_IO, GO_LIBS) if go else (JS_IO, JS_LIBS)
    if name in direct or name.partition(".")[0] in libraries:
        file["effects"].append(dict(line=line(node), name=name.split("(")[0][:100]))
