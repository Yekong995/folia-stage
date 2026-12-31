"""Build and invoke git-cliff. Only git-cliff reads, groups, and renders commits."""
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

# Upstream orhun/git-cliff v2.14.2. Only the temporary source tree is patched.
REV = "5d996de8220d26c0cb8ff329d31791570cab262f"
TEMP = Path(os.environ["RUNNER_TEMP"]).resolve()
EXE = "git-cliff.exe" if os.name == "nt" else "git-cliff"
CLI = TEMP / "cliff-bin" / EXE


def read(*args, cwd=None):
    return subprocess.check_output(args, cwd=cwd, encoding="utf-8").strip()


def patch(src):
    manifest = src / "git-cliff-core/Cargo.toml"
    toml = manifest.read_text(encoding="utf-8")
    marker = '[dependencies.git2]\nversion = "0.21"'
    if toml.count(marker) != 1:
        raise RuntimeError("Unexpected git2 dependency. Check the pinned revision.")
    manifest.write_text(toml.replace(marker, marker + '\nfeatures = ["unstable-sha256"]'), encoding="utf-8")
    # git2 0.21 Oid::from_str assumes SHA-1 even with the optional feature.
    repo = src / "git-cliff-core/src/repo.rs"
    code = repo.read_text(encoding="utf-8")
    if code.count("Oid::from_str(") != 3:
        raise RuntimeError("Unexpected git-cliff OID parser. Review before updating.")
    code = code.replace("Oid::from_str(", "parse_cliff_oid(")
    code += """
fn parse_cliff_oid(s: &str) -> StdResult<Oid, git2::Error> {
    if s.len() == 64 {
        Oid::from_str_ext(s, git2::ObjectFormat::Sha256)
    } else {
        Oid::from_str(s)
    }
}
"""
    repo.write_text(code, encoding="utf-8")


def build():
    with tempfile.TemporaryDirectory(dir=TEMP) as tmp:
        src = Path(tmp)
        # This repository holds only the public upstream source code.
        subprocess.run(["git", "init", "--quiet", "--object-format=sha1"], cwd=src, check=True)
        subprocess.run(["git", "fetch", "--depth=1", "--no-tags",
                        "https://github.com/orhun/git-cliff.git", REV], cwd=src, check=True)
        subprocess.run(["git", "checkout", "--quiet", "--detach", REV], cwd=src, check=True)
        if read("git", "rev-parse", "HEAD", cwd=src) != REV:
            raise RuntimeError("Unexpected upstream commit")
        patch(src)
        env = dict(os.environ, CARGO_PROFILE_RELEASE_LTO="false",
                   CARGO_PROFILE_RELEASE_CODEGEN_UNITS="16", CARGO_PROFILE_RELEASE_OPT_LEVEL="1")
        subprocess.run(["cargo", "build", "--locked", "--release", "-p", "git-cliff",
                        "--bin", "git-cliff", "--target-dir", str(src / "target")],
                       cwd=src, env=env, check=True)
        CLI.parent.mkdir(exist_ok=True)
        shutil.copy2(src / "target/release" / EXE, CLI)


def test():
    subprocess.run([CLI, "--version"], check=True)
    with tempfile.TemporaryDirectory(dir=TEMP) as tmp:
        root = Path(tmp)
        def git(*args):
            return read("git", *args, cwd=root)
        git("init", "-q", "--object-format=sha256", "-b", "main")
        git("config", "user.name", "CI")
        git("config", "user.email", "ci@example.invalid")
        (root / "cliff.toml").write_text(
            '[changelog]\nheader = "CHECK-START\\n"\nfooter = "CHECK-END\\n"\n'
            'body = "{{ version }} {% for c in commits %}{{ c.id }} {{ c.message }} {% endfor %}"\n'
            '[git]\nconventional_commits = true\n', encoding="utf-8")
        for tag, msg in [("v1.0.0", "first-entry"), ("v1.1.0-beta.1", "second-entry")]:
            git("commit", "-q", "--allow-empty", "-m", "feat: " + msg)
            git("tag", "-a", tag, "-m", tag)
            head = git("rev-parse", "HEAD")
            revision = head if tag == "v1.0.0" else "refs/tags/v1.0.0..HEAD"
            rendered = read(CLI, "--config", "cliff.toml", revision, cwd=root)
            if (len(head) != 64 or not all(x in rendered for x in (head, msg, tag, "CHECK-START", "CHECK-END"))
                    or (msg == "second-entry" and "first-entry" in rendered)):
                raise RuntimeError(f"SHA-256 smoke test failed for {tag}: {rendered!r}")
        print("git-cliff SHA-256 smoke test passed.")


def version(tag):
    m = re.fullmatch(r"v([0-9]+)\.([0-9]+)\.([0-9]+)(?:-(alpha|beta|rc)\.([0-9]+))?", tag)
    if m:
        major, minor, patch_num, stage, n = m.groups()
        return (int(major), int(minor), int(patch_num),
                {"alpha": 0, "beta": 1, "rc": 2, None: 3}[stage], int(n or 0))


def base_for(tag, releases, reachable):
    current = version(tag)
    if current is None:
        raise ValueError(f"Expected vX.Y.Z, optionally followed by -alpha.N, -beta.N or -rc.N: {tag}")
    candidates = []
    for release in releases:
        name = release["tag_name"]
        prev = version(name)
        if release["draft"] or not prev or name not in reachable or prev >= current:
            continue
        if current[3] == 3 and (release["prerelease"] or prev[3] != 3):
            continue
        candidates.append((prev, name))
    return max(candidates)[1] if candidates else None


def render():
    tag = os.environ["GITHUB_REF_NAME"]
    if os.environ.get("GITHUB_REF_TYPE") != "tag" or version(tag) is None:
        raise SystemExit("Only version-tag runs may generate release notes.")
    if not Path("cliff.toml").is_file():
        raise SystemExit("Missing cliff.toml at repository root.")
    if read("git", "rev-parse", "--is-shallow-repository") != "false":
        raise SystemExit("Set fetch-depth: 0 on actions/checkout.")
    head = read("git", "rev-parse", "HEAD")
    if read("git", "rev-parse", f"refs/tags/{tag}^{{commit}}") != head:
        raise SystemExit("The tag no longer points to this checkout.")
    repo = os.environ["GITHUB_REPOSITORY"]
    pages = json.loads(read("gh", "api", "--paginate", "--slurp", f"repos/{repo}/releases?per_page=100"))
    reachable = set(read("git", "tag", "--merged", "HEAD").splitlines())
    base = base_for(tag, (r for page in pages for r in page), reachable)
    # Restrict boundaries to the current release and its published predecessor.
    # This keeps failed tags and intermediate beta tags from splitting the notes.
    tags = [tag] + ([base] if base else [])
    pattern = "^(" + "|".join(re.escape(t) for t in tags) + ")$"
    revision = f"refs/tags/{base}..HEAD" if base else head
    print(f"git-cliff: {base or '(start)'}..{tag}", flush=True)
    output = Path("RELEASE.md")
    if output.is_symlink():
        raise SystemExit("Refusing a symbolic link for RELEASE.md")
    with tempfile.TemporaryDirectory(dir=TEMP) as tmp:
        notes = Path(tmp) / "notes.md"
        subprocess.run([CLI, "--config", "cliff.toml", "--tag-pattern", pattern,
                        "--output", notes, revision], check=True,
                       env=dict(os.environ, GITHUB_TOKEN=os.environ["GH_TOKEN"]))
        if not notes.read_text(encoding="utf-8").strip():
            raise SystemExit("git-cliff generated empty notes. Check the release range and cliff.toml.")
        shutil.copyfile(notes, output)


if __name__ == "__main__":
    {"build": build, "test": test, "render": render}[sys.argv[1]]()
