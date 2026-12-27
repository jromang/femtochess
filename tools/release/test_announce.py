"""Release announcements with a simulated forum and no posting credentials."""

import json
import re
import sys
from pathlib import Path
from unittest.mock import patch
from urllib.parse import parse_qs, urlsplit

import announce
import pytest

TAG = "v1.2.3"
CHANGELOG = """## [Unreleased]

- [Next](https://example.org/next)

## [1.2.3] - 2026-12-25

- [Report](https://example.org/report) (#123)

## [1.2.2] - 2026-12-01

- [Earlier](https://example.org/earlier)
"""
POST = announce.announcement(TAG, CHANGELOG)


def release(**fields: object) -> tuple[int, bytes]:
    data = {
        "tag_name": TAG,
        "prerelease": False,
        "draft": False,
        "assets": [{"name": name, "state": "uploaded", "size": 20} for name in POST.downloads],
        **fields,
    }
    return 200, json.dumps(data).encode()


def test_version_and_public_links() -> None:
    assert "https://example.org/report" in POST.body
    assert "https://example.org/next" not in POST.body
    assert "https://example.org/earlier" not in POST.body
    assert "https://github.com/jromang/femtochess/issues/123" in POST.body
    assert "https://jromang.github.io/femtochess/" in POST.body
    assert len(POST.downloads) == 2
    for name in POST.downloads:
        assert f"/download/{TAG}/{name}" in POST.body
    assert "{{" not in POST.body


@pytest.mark.parametrize("tag", ["main", "1.2.3", "v1.2.3-beta", "v1.2.3/other"])
def test_stable_tags_only(tag: str) -> None:
    with pytest.raises(ValueError):
        announce.announcement(tag, CHANGELOG)


def test_preview_is_offline(capsys: pytest.CaptureFixture[str], tmp_path: Path) -> None:
    (tmp_path / "CHANGELOG.md").write_text(CHANGELOG)
    with (
        patch.object(sys, "argv", ["announce.py", TAG]),
        patch.object(announce, "ROOT", tmp_path),
        patch("announce.request") as request,
    ):
        announce.main()
    request.assert_not_called()
    assert POST.body in capsys.readouterr().out


def composer_fields(summary: str) -> dict[str, list[str]]:
    links = re.findall(r"\]\((https://[^)\s]+)\)", summary)
    assert len(links) == 1
    assert len(links[0]) <= announce.MAX_COMPOSER_URL
    url = urlsplit(links[0])
    assert (url.scheme, url.netloc, url.path) == ("https", announce.FORUM, "/new-topic")
    assert not url.fragment
    return parse_qs(url.query, keep_blank_values=True, strict_parsing=True)


def test_summary_opens_a_complete_draft_offline(
    capsys: pytest.CaptureFixture[str], tmp_path: Path
) -> None:
    changelog = CHANGELOG.replace("Report", "Échecs & C++ (100%) 🏆\n#1 &category_id=9")
    (tmp_path / "CHANGELOG.md").write_text(changelog)
    post = announce.announcement(TAG, changelog)
    with (
        patch.object(sys, "argv", ["announce.py", TAG, "--forum-summary"]),
        patch.object(announce, "ROOT", tmp_path),
        patch.dict("os.environ", {}, clear=True),
        patch("announce.request") as request,
    ):
        announce.main()
    request.assert_not_called()
    assert composer_fields(capsys.readouterr().out) == {
        "category_id": [str(announce.CATEGORY)],
        "title": [post.title],
        "body": [post.body],
    }


@pytest.mark.parametrize(
    ("intro", "keep_intro"),
    [
        pytest.param("**♟**\n\n[Bridge](https://example.org/bridge)", True, id="short"),
        pytest.param("", False, id="absent"),
        pytest.param("♟" * 1000, False, id="oversized"),
    ],
)
def test_long_encoded_body_keeps_a_publishable_draft(intro: str, keep_intro: bool) -> None:
    changelog = CHANGELOG.replace("- [Report]", f"{intro}\n\n### Fixed\n\n- [Report]")
    changelog = changelog.replace("Report", "♞" * 1000)
    post = announce.announcement(TAG, changelog)
    summary = announce.forum_summary(post)
    fields = composer_fields(summary)
    assert fields["category_id"] == [str(announce.CATEGORY)]
    assert fields["title"] == [post.title]
    [body] = fields["body"]
    assert "♞" in post.body and "♞" not in body
    if keep_intro:
        assert body.startswith(intro)
    else:
        assert "♟" not in body
    for name in post.downloads:
        assert f"/download/{TAG}/{name}" in body
    assert "https://jromang.github.io/femtochess/" in body
    assert f"https://github.com/{announce.REPO}/releases/tag/{TAG}" in body
    assert "forum-announcement" in summary


def test_summary_and_publication_are_mutually_exclusive() -> None:
    with (
        patch.object(sys, "argv", ["announce.py", TAG, "--forum-summary", "--publish"]),
        patch("announce.request") as request,
        pytest.raises(SystemExit) as error,
    ):
        announce.main()
    assert error.value.code == 2
    request.assert_not_called()


def test_missing_key_cannot_publish(tmp_path: Path) -> None:
    (tmp_path / "CHANGELOG.md").write_text(CHANGELOG)
    with (
        patch.object(sys, "argv", ["announce.py", TAG, "--publish"]),
        patch.object(announce, "ROOT", tmp_path),
        patch.dict("os.environ", {}, clear=True),
        patch("announce.request") as request,
        pytest.raises(SystemExit),
    ):
        announce.main()
    request.assert_not_called()


def test_waits_for_both_uploads_then_posts_once() -> None:
    pending = [{"name": name, "state": "uploaded", "size": 0} for name in POST.downloads]
    responses = [
        (404, b""),
        release(assets=[]),
        release(assets=pending),
        release(),
        (200, b'{"topic_id": 7}'),
    ]
    with patch("announce.request", side_effect=responses) as http, patch("time.sleep") as wait:
        announce.publish(POST)
    assert wait.call_count == 2
    assert http.call_count == len(responses)
    host, path, payload = http.call_args.args
    assert host == announce.FORUM and path == "/posts.json"
    assert json.loads(payload) == {
        "title": POST.title,
        "raw": POST.body,
        "category": announce.CATEGORY,
        "external_id": POST.external_id,
    }


def test_rerun_finds_the_existing_topic() -> None:
    with patch("announce.request", return_value=(302, b"")) as http:
        announce.publish(POST)
    http.assert_called_once_with(announce.FORUM, f"/t/external_id/{POST.external_id}")


@pytest.mark.parametrize(
    "response",
    [release(tag_name="v1.2.4"), release(draft=True), release(prerelease=True)],
)
def test_ineligible_release_is_never_sent(response: tuple[int, bytes]) -> None:
    with patch("announce.request", side_effect=[(404, b""), response]), pytest.raises(ValueError):
        announce.publish(POST)


def test_missing_download_times_out() -> None:
    with (
        patch("announce.request", side_effect=[(404, b"")] + [release(assets=[])] * 31) as http,
        patch("time.sleep"),
        pytest.raises(TimeoutError),
    ):
        announce.publish(POST)
    assert all(len(call.args) == 2 for call in http.call_args_list)


@pytest.mark.parametrize("failure", [401, 403, 429, 500])
def test_lookup_errors_do_not_create_a_topic(failure: int) -> None:
    with (
        patch("announce.request", return_value=(failure, b"")) as http,
        pytest.raises(RuntimeError),
    ):
        announce.publish(POST)
    assert http.call_count == 1


def test_a_failed_post_is_not_repeated() -> None:
    with (
        patch("announce.request", side_effect=[(404, b""), release(), (502, b"")]) as http,
        pytest.raises(RuntimeError),
    ):
        announce.publish(POST)
    assert http.call_count == 3
