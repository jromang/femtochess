"""Preview a stable release for Discourse. Only the post-deployment job uses --publish."""

import argparse
import json
import os
import re
import sys
import time
from dataclasses import dataclass
from http.client import HTTPSConnection
from pathlib import Path
from urllib.parse import quote, urlencode

from notes import changes, fill

FORUM = "femtochess.discourse.group"
CATEGORY = 4  # Announcements
REPO = "jromang/femtochess"
ROOT = Path(__file__).resolve().parents[2]
# Leave room for the rest of the HTTP request line on proxies with an 8 KiB buffer.
MAX_COMPOSER_URL = 8000


@dataclass(frozen=True)
class Announcement:
    tag: str
    changes: str
    footer: str
    downloads: frozenset[str]

    @property
    def body(self) -> str:
        return f"{self.changes}\n\n{self.footer}"

    @property
    def title(self) -> str:
        return f"FemtoChess {self.tag[1:]} is available"

    @property
    def external_id(self) -> str:
        # Discourse's external topic IDs accept letters, digits, underscores and hyphens.
        return "femtochess-" + self.tag.replace(".", "-")


def announcement(tag: str, changelog: str) -> Announcement:
    if not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", tag):
        raise ValueError("Expected a stable release tag such as v0.2.9")
    version = tag[1:]
    intro, marker, _ = (
        Path(__file__).with_name("notes.md").read_text().partition("\n## Signed update")
    )
    if not marker:
        raise ValueError("Missing release notes introduction")
    base = f"https://github.com/{REPO}"
    section = changes(changelog, version)
    section = re.sub(r"\(#([0-9]+)\)", rf"([#\1]({base}/issues/\1))", section)
    footer = fill(
        intro,
        {"changes": "### Downloads", "version": version, "short": tag, "commit": tag},
    )
    prefix = f"{base}/releases/download/{tag}/"
    packages = re.findall(re.escape(prefix) + r"([\w.-]+\.zip)\)", footer)
    if len(set(packages)) < 2:
        raise ValueError("Missing desktop downloads in the release notes")
    footer += f"\n[Full release notes]({base}/releases/tag/{tag})\n"
    footer += "\nThank you to everyone who tested this release and shared feedback on the forum!\n"
    return Announcement(tag=tag, changes=section, footer=footer, downloads=frozenset(packages))


def composer_url(post: Announcement, body: str) -> str:
    fields = {"category_id": str(CATEGORY), "title": post.title, "body": body}
    return f"https://{FORUM}/new-topic?" + urlencode(fields, quote_via=quote)


def forum_summary(post: Announcement) -> str:
    """Render a review link for the Actions summary without contacting Discourse."""
    url = composer_url(post, post.body)
    if len(url) > MAX_COMPOSER_URL:
        # Keep whole introductory paragraphs, including any upgrade instructions.
        intro = re.split(r"^### ", post.changes, maxsplit=1, flags=re.M)[0].strip()
        url = composer_url(post, f"{intro}\n\n{post.footer}" if intro else post.footer)
        if len(url) > MAX_COMPOSER_URL:
            url = composer_url(post, post.footer)
        if len(url) > MAX_COMPOSER_URL:
            raise ValueError("The download instructions alone exceed the forum link limit")
        instructions = (
            "The editor opens with a shorter announcement linking to the full release notes. "
            "The full text is in `announcement.md` in the `forum-announcement` artefact."
        )
    else:
        instructions = "The editor opens with the announcement ready for review."
    return (
        f"### Forum announcement for {post.tag}\n\n"
        f"**[Publish on the forum]({url})**\n\n"
        f"{instructions} Check both downloads and look for an existing announcement "
        "before selecting **Create Topic** in Discourse.\n"
    )


def request(host: str, path: str, payload: bytes | None = None) -> tuple[int, bytes]:
    # Never follow a redirect with the posting credentials.
    headers = {"User-Agent": "FemtoChess-release", "Accept": "application/json"}
    if payload is not None:
        if host != FORUM or path != "/posts.json":
            raise ValueError("Unexpected destination for a forum post")
        headers.update(
            {
                "Api-Key": os.environ["DISCOURSE_API_KEY"],
                "Api-Username": os.environ["DISCOURSE_API_USERNAME"],
                "Content-Type": "application/json",
            }
        )
    conn = HTTPSConnection(host, timeout=20)
    try:
        conn.request("GET" if payload is None else "POST", path, payload, headers)
        response = conn.getresponse()
        limit = 1024 * 1024
        data = response.read(limit + 1)
        if len(data) > limit:
            raise ValueError(f"Oversized response from {host}")
        return response.status, data
    finally:
        conn.close()


def ready(post: Announcement) -> bool:
    status, data = request("api.github.com", f"/repos/{REPO}/releases/latest")
    if status != 200:
        raise RuntimeError(f"GitHub release lookup returned HTTP {status}")
    release = json.loads(data)
    if release["tag_name"] != post.tag or release["draft"] or release["prerelease"]:
        raise ValueError(f"{post.tag} is not the latest stable release")
    uploaded = {
        file["name"]
        for file in release["assets"]
        if file["state"] == "uploaded" and file["size"] > 0
    }
    return post.downloads <= uploaded


def publish(post: Announcement) -> None:
    status, _ = request(FORUM, f"/t/external_id/{post.external_id}")
    if status in {301, 302, 307, 308}:
        print(f"Announcement already exists for {post.tag}")
        return
    if status != 404:
        raise RuntimeError(f"Discourse topic lookup returned HTTP {status}")

    # The desktop workflow runs independently of the firmware deployment.
    for attempt in range(31):
        if ready(post):
            break
        if attempt == 30:
            raise TimeoutError(f"Desktop packages missing for {post.tag}")
        time.sleep(30)

    payload = json.dumps(
        {
            "title": post.title,
            "raw": post.body,
            "category": CATEGORY,
            "external_id": post.external_id,
        }
    ).encode()
    status, data = request(FORUM, "/posts.json", payload)
    if status not in {200, 201}:
        raise RuntimeError(f"Discourse returned HTTP {status}. Check the topic before retrying.")
    topic = json.loads(data).get("topic_id")
    if not isinstance(topic, int) or topic <= 0:
        raise ValueError("No topic ID returned. Check the moderation queue before retrying.")
    print(f"https://{FORUM}/t/{topic}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tag")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument(
        "--forum-summary", action="store_true", help="Print a manual publication link"
    )
    mode.add_argument("--publish", action="store_true")
    args = parser.parse_args()
    post = announcement(args.tag, (ROOT / "CHANGELOG.md").read_text())
    if args.forum_summary:
        print(forum_summary(post))
        return
    if not args.publish:
        print(f"# {post.title}\n\n{post.body}")
        return
    if not os.getenv("DISCOURSE_API_KEY") or not os.getenv("DISCOURSE_API_USERNAME"):
        sys.exit("Discourse credentials are missing")
    publish(post)


if __name__ == "__main__":
    main()
