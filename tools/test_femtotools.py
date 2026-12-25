"""The shared module's downloads: only the file its hash names is ever left under its name."""

import hashlib
import subprocess
from pathlib import Path

import femtotools
import pytest
from femtotools import PackFile, WrongFile


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


@pytest.fixture
def web(monkeypatch: pytest.MonkeyPatch) -> dict[str, bytes]:
    """What is at each URL. Taken out once downloaded: a second download fails."""
    pages: dict[str, bytes] = {}
    monkeypatch.setattr(femtotools, "curl", lambda url, target: target.write_bytes(pages.pop(url)))
    return pages


def files(folder: Path) -> list[str]:
    return sorted(p.relative_to(folder).as_posix() for p in folder.rglob("*") if p.is_file())


def test_a_file_is_downloaded_once(tmp_path: Path, web: dict[str, bytes]) -> None:
    web["https://a"] = b"book"
    entry = PackFile(path="books/a.bin", url="https://a", size=4, sha256=digest(b"book"))
    first = femtotools.fetch(entry, tmp_path)
    assert first.read_bytes() == b"book"
    assert femtotools.fetch(entry, tmp_path) == first
    assert files(tmp_path) == ["books/a.bin"]


def test_a_wrong_download_leaves_nothing(tmp_path: Path, web: dict[str, bytes]) -> None:
    web["https://a"] = b"tampered"
    entry = PackFile(path="a.bin", url="https://a", size=4, sha256=digest(b"book"))
    with pytest.raises(WrongFile):
        femtotools.fetch(entry, tmp_path)
    assert files(tmp_path) == []


def test_a_wrong_file_on_the_card_is_replaced(tmp_path: Path, web: dict[str, bytes]) -> None:
    (tmp_path / "a.bin").write_bytes(b"old")
    web["https://a"] = b"book"
    entry = PackFile(path="a.bin", url="https://a", size=4, sha256=digest(b"book"))
    assert femtotools.fetch(entry, tmp_path).read_bytes() == b"book"


def test_another_folder_spares_the_download(tmp_path: Path, web: dict[str, bytes]) -> None:
    card, cache = tmp_path / "card", tmp_path / "cache"
    card.mkdir()
    (card / "a.bin").write_bytes(b"book")
    entry = PackFile(path="a.bin", url="https://a", size=4, sha256=digest(b"book"))
    assert femtotools.fetch(entry, cache, [card]) == card / "a.bin"
    assert not cache.exists()


def joined(sha256: str) -> PackFile:
    parts = ["https://a", "https://b"]
    return PackFile(path="openings.tsv", join="tsv", parts=parts, size=0, sha256=sha256)


def test_tables_are_joined_under_one_header(tmp_path: Path, web: dict[str, bytes]) -> None:
    table = b"eco\tname\tpgn\nA00\tGrob\tg4\nB00\tOwen\tb6\n"
    web["https://a"] = b"eco\tname\tpgn\nA00\tGrob\tg4\n"
    web["https://b"] = b"eco\tname\tpgn\nB00\tOwen\tb6\n"
    assert femtotools.fetch(joined(digest(table)), tmp_path).read_bytes() == table
    assert files(tmp_path) == ["openings.tsv"]


def test_a_joined_table_is_checked_too(tmp_path: Path, web: dict[str, bytes]) -> None:
    web["https://a"] = web["https://b"] = b"eco\tname\tpgn\n"
    with pytest.raises(WrongFile):
        femtotools.fetch(joined(digest(b"other")), tmp_path)
    assert files(tmp_path) == []


def test_a_checkout_is_of_the_commit(tmp_path: Path) -> None:
    source = tmp_path / "source"

    def git(*args: str) -> str:
        who = ["-c", "user.name=Test", "-c", "user.email=test@example.org"]
        command = ["git", "-C", str(source), *who, "-c", "commit.gpgsign=false", *args]
        return subprocess.run(command, check=True, capture_output=True, text=True).stdout.strip()

    (source / "voices").mkdir(parents=True)
    git("init", "--quiet")
    git("config", "uploadpack.allowAnySHA1InWant", "true")
    git("config", "uploadpack.allowFilter", "true")
    (source / "voices/a").write_text("first")
    git("add", ".")
    git("commit", "--quiet", "-m", "first")
    commit = git("rev-parse", "HEAD")
    (source / "voices/a").write_text("second")
    git("commit", "--quiet", "-am", "second")

    folder = femtotools.checkout(source.as_uri(), commit, tmp_path / "copy", only="voices")
    assert (folder / "voices/a").read_text() == "first"
    assert femtotools.checkout("nowhere", commit, folder) == folder


def test_the_pack_names_a_hash_and_a_pinned_source_for_each_file() -> None:
    entries = [entry for files in femtotools.pack_files().values() for entry in files]
    assert entries
    for entry in entries:
        assert len(bytes.fromhex(entry["sha256"])) == 32
        for url in [entry["url"]] if "url" in entry else entry.get("parts", []):
            assert url.startswith("https://")
            assert not {"main", "master", "HEAD"} & set(url.split("/")), url
