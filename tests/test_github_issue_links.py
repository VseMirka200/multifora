"""Проверки ссылок приложения, документации и шаблонов GitHub Issues."""

import unittest
from pathlib import Path

from app.config.app_identity import (
    DOCUMENTATION_URL,
    GITHUB_NEW_ISSUE_URL,
    GUIDE_URL,
    PROJECT_CONTRIBUTING_URL,
    RELEASES_URL,
    REPO_PAGE,
)


class GitHubLinksTests(unittest.TestCase):
    def test_project_contribution_link_points_to_the_published_document(self):
        self.assertEqual(PROJECT_CONTRIBUTING_URL, f"{DOCUMENTATION_URL}development/contributing/")
        self.assertTrue(Path("docs/development/contributing.md").is_file())

    def test_reporting_opens_template_chooser(self):
        self.assertEqual(GITHUB_NEW_ISSUE_URL, REPO_PAGE + "/issues/new/choose")

    def test_documentation_links_to_the_published_guide(self):
        readme = Path("README.md").read_text(encoding="utf-8")
        self.assertIn(f"({DOCUMENTATION_URL})", readme)
        self.assertIn(f"({GUIDE_URL})", readme)
        self.assertIn(f"site_url: {DOCUMENTATION_URL}\n", Path("mkdocs.yml").read_text(encoding="utf-8"))

    def test_installation_guide_links_to_the_release_list(self):
        guide = Path("docs/guide/install.md").read_text(encoding="utf-8")
        self.assertIn(f"[страницу выпусков на GitHub]({RELEASES_URL})", guide)

    def test_five_russian_issue_templates_exist(self):
        directory = Path(__file__).resolve().parent.parent / ".github/ISSUE_TEMPLATE"
        names = ("bug.md", "file.md", "feature.md", "ui.md", "question.md")
        self.assertEqual({p.name for p in directory.glob("*.md")}, set(names))
        for name in names:
            template = (directory / name).read_text(encoding="utf-8")
            self.assertTrue(template.startswith("---\nname: "))
            self.assertIn("\nabout: ", template)
            self.assertIn("\ntitle: ", template)
            self.assertIn("\n## ", template)
            self.assertIn("персональные данные", template)

    def test_no_legacy_platform_mentions(self):
        root = Path(__file__).resolve().parent.parent
        paths = (
            root / "app",
            root / "core",
            root / "tests",
            root / "docs",
            root / ".github",
        )
        candidates = [root / "README.md"]
        for folder in paths:
            if folder.exists():
                candidates.extend(
                    p for p in folder.rglob("*") if p.is_file() and p.suffix in (".py", ".md", ".yml", ".yaml", ".txt")
                )
        # Собираем строку, чтобы сама проверка не содержала искомое имя.
        legacy_name = "Git" + "Flic"
        for file in candidates:
            with self.subTest(file=str(file.relative_to(root))):
                self.assertNotIn(
                    legacy_name.casefold(),
                    file.read_text(encoding="utf-8").casefold(),
                )


if __name__ == "__main__":
    unittest.main()
