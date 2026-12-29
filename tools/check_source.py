import io
import posixpath
import re
import subprocess
import tokenize
from pathlib import Path, PurePosixPath

ROOT = Path(__file__).resolve().parents[1]
FOLDERS = {
    ".": (
        r"\.[a-z]+|\.gitguardian\.yaml|[A-Z_]+\.md|LICENSE|build\.rs|Cargo\.(?:toml|lock)"
        r"|rust-toolchain\.toml|pyproject\.toml|checks\.json|engine_status\.json"
    ),
    ".github/workflows": r"[a-z_]+\.yml",
    "contracts": r"[a-z_]+\.json",
    "docs": r"[a-z_]+\.md",
    "examples": r"[a-z_]+\.json",
    "skills/agent-knowledge-engine": r"SKILL\.md",
    "src": r"[a-z_][a-z_0-9]*\.rs|ake\.manifest",
    "src/operations": r"[a-z_]+\.rs",
    "tests": r"[a-z_]+\.(?:py|rs)",
    "tests/fixtures": r"[a-z_]+\.txt",
    "tools": r"[a-z_]+\.py",
    "verification_tools": r"README\.md|[a-z_]+\.(?:py|in|txt|json)",
}
RUST_TOKEN = re.compile(
    r'(?P<raw>(?:b|c)?r(?P<hashes>\#*)".*?"(?P=hashes))'
    r'|[bc]?"(?:\\.|[^"\\])*"'
    r"|b?'(?:\\(?:u\{[^}]*\}|x..|.)|[^\\'])'"
    r"|'\w+|(?P<line>//[^\n]*)|(?P<block>/\*)|\w+|::|[^\s]",
    re.DOTALL,
)
BLOCK_MARK = re.compile(r"/\*|\*/")
TOML_TOKEN = re.compile(
    r'""".*?(?<!\\)(?:\\\\)*"""{1,3}|\'\'\'.*?\'\'\'{1,3}'
    r'|"(?:\\.|[^"\\])*"|\'[^\'\n]*\'|(?P<comment>\#[^\n]*)',
    re.DOTALL,
)
YAML_TOKEN = re.compile(r"""(?<!\S)(?P<comment>\#.*)|(?:^|(?<=[\s:[{,]))(?P<quote>["'])""")
YAML_QUOTE_END = {'"': re.compile(r'\\.|"'), "'": re.compile(r"''|'")}
YAML_BLOCK = re.compile(r"(?:^|:\s+|-\s+)[>|]([1-9]?[+-]?|[+-][1-9])\s*$")
FILES_IN_TEXT = re.compile(
    r"(?<![\w./:@-])[\w.-]+(?:/[\w.-]+)*\.(?:md|py|rs|json|toml|yml|yaml|txt|lock|in)\b"
)
MARKDOWN_LINK = re.compile(r"\]\(<?([^\s)>]+)>?(?:\s+\"[^\"]*\")?\)")
CODE_PATH = re.compile(r"(?<![\w/])(?:\./)?[\w.-]+(?:/[\w.-]+)+")
STORAGE_DEPENDENCIES = {
    "error",
    "hashes_and_random_ids",
    "json",
    "text_tokens",
    "time_utc",
    "trace_id",
}
PYTHON_DIRECTIVES = {
    ("tools/measure_recall_quality.py", "# fmt: skip"),
}
CONFIG_SUFFIXES = {".yml", ".yaml", ".toml", ".ini"}


def repository_files(root: Path) -> set[str]:
    result = subprocess.check_output(
        ["git", "ls-files", "--cached", "--others", "--exclude-standard", "-z"], cwd=root
    )
    return {name for name in result.decode("utf-8").split("\0") if name and (root / name).is_file()}


def rust_findings(name: str, text: str) -> list[str]:
    findings = []
    tokens: list[tuple[str, int]] = []
    position = 0
    while match := RUST_TOKEN.search(text, position):
        start = match.start()
        position = match.end()
        body = match.group()
        if match.lastgroup == "block":
            depth = 1
            while depth:
                mark = BLOCK_MARK.search(text, position)
                if mark is None:
                    raise ValueError(f"{name}: unclosed Rust block comment")
                depth += 1 if mark.group() == "/*" else -1
                position = mark.end()
            body = text[start:position]
        line = text.count("\n", 0, start) + 1
        if match.lastgroup in {"line", "block"}:
            doc = re.match(r"///(?!/)|//!|/\*!|/\*\*(?![*/])", body)
            safety = name == "src/platform.rs" and body.startswith("// SAFETY:")
            if not doc and not safety:
                findings.append(f"{name}:{line}: ordinary_comment")
        else:
            tokens.append((body, line))
    if name == "src/store.rs":
        for (token, line), (separator, _), (dependency, _) in zip(
            tokens, tokens[1:], tokens[2:], strict=False
        ):
            if (
                token in {"crate", "super"}
                and separator == "::"
                and dependency not in STORAGE_DEPENDENCIES
                and (token, dependency) != ("super", "*")
            ):
                findings.append(f"{name}:{line}: wrong_import_direction: {dependency}")
    return findings


def yaml_comments(text: str) -> list[int]:
    comments: list[int] = []
    block_indent = 0
    infer_indent = False
    quote = ""
    for line_number, line in enumerate(text.splitlines(), 1):
        content = line.lstrip()
        indent = len(line) - len(content)
        if block_indent and (not content or indent >= block_indent):
            if infer_indent and content:
                block_indent = indent
                infer_indent = False
            continue
        block_indent = 0
        position = 0
        header = line
        while position < len(line):
            if quote:
                closing = next(
                    (
                        token
                        for token in YAML_QUOTE_END[quote].finditer(line, position)
                        if token.group() == quote
                    ),
                    None,
                )
                if closing is None:
                    break
                quote = ""
                position = closing.end()
            elif token := YAML_TOKEN.search(line, position):
                if token.lastgroup == "comment":
                    comments.append(line_number)
                    header = line[: token.start()]
                    break
                quote = token.group()
                position = token.end()
            else:
                break
        if not quote and (block := YAML_BLOCK.search(header)):
            width = block[1].strip("+-")
            infer_indent = not width
            if header[block.start() :].startswith(":") and (entry := re.match(r"-\s+", content)):
                indent += entry.end()
            block_indent = indent + int(width or "1")
    return comments


def source_findings(name: str, text: str) -> list[str]:
    path = PurePosixPath(name)
    suffix = path.suffix
    if suffix == ".rs":
        return rust_findings(name, text)
    if suffix == ".py":
        return [
            f"{name}:{token.start[0]}: ordinary_comment"
            for token in tokenize.generate_tokens(io.StringIO(text).readline)
            if token.type == tokenize.COMMENT and (name, token.string) not in PYTHON_DIRECTIVES
        ]
    if suffix in {".yml", ".yaml"}:
        return [f"{name}:{line}: ordinary_comment" for line in yaml_comments(text)]
    if suffix == ".toml":
        lines = (
            text.count("\n", 0, token.start()) + 1
            for token in TOML_TOKEN.finditer(text)
            if token.lastgroup == "comment"
        )
        return [f"{name}:{line}: ordinary_comment" for line in lines]
    if suffix == ".ini" or path.name == ".editorconfig":
        return [
            f"{name}:{line}: ordinary_comment"
            for line, value in enumerate(text.splitlines(), 1)
            if value.lstrip().startswith(("#", ";"))
        ]
    return []


def readme_findings(text: str, names: set[str]) -> list[str]:
    paths = {path for name in names for path in (name, *map(str, PurePosixPath(name).parents))}
    basenames = {PurePosixPath(name).name for name in names}
    findings = []
    for line, value in enumerate(text.splitlines(), 1):
        links = {match.group(1) for match in MARKDOWN_LINK.finditer(value)}
        prose = MARKDOWN_LINK.sub("", value)
        prose = re.sub(r"(?:https?://|[A-Za-z]:[/\\]|(?<![\w./])/)\S+", "", prose)
        candidates = {match.group() for match in FILES_IN_TEXT.finditer(prose)}
        for span in re.findall(r"`([^`]+)`", prose):
            candidates.update(match.group() for match in CODE_PATH.finditer(span))
        for target in sorted(candidates | links):
            path = target.split("#", 1)[0]
            if not path or re.match(r"(?:[\w+.-]+:|/)", path):
                continue
            if posixpath.normpath(path) not in paths and (target in links or path not in basenames):
                findings.append(f"README_AI.md:{line}: dead_path: {path}")
    return findings


def check(root: Path) -> list[str]:
    names = repository_files(root)
    findings = []
    for name in sorted(names):
        path = PurePosixPath(name)
        is_config = path.suffix in CONFIG_SUFFIXES or path.name == ".editorconfig"
        in_place = re.fullmatch(FOLDERS.get(str(path.parent), r"(?!)"), path.name)
        if not in_place:
            findings.append(f"{name}: wrong_place")
        if is_config or (in_place and path.suffix in {".rs", ".py"}):
            findings.extend(source_findings(name, (root / name).read_text(encoding="utf-8")))
    if "README_AI.md" not in names:
        findings.append("README_AI.md: missing")
    else:
        findings.extend(readme_findings((root / "README_AI.md").read_text(encoding="utf-8"), names))
    return findings


def main() -> int:
    findings = check(ROOT)
    for finding in findings:
        print(finding)
    return int(bool(findings))


if __name__ == "__main__":
    raise SystemExit(main())
