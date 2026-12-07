import os
import unittest
from unittest.mock import patch
from urllib.error import HTTPError

from app.config.app_identity import APP_VERSION
from app.integrations.updates import checker as update_checker


class UpdateCheckerTests(unittest.TestCase):
    def test_get_local_version_uses_app_version_and_environment_override(self):
        with patch.dict(os.environ, {}, clear=True):
            self.assertEqual(update_checker.get_local_version(), APP_VERSION)
        with patch.dict(os.environ, {"MULTIFORA_VERSION": "v2.0.0"}, clear=True):
            self.assertEqual(update_checker.get_local_version(), "v2.0.0")

    def test_fetch_latest_release_returns_tag(self):
        release = {
            "tag_name": "v1.2.0",
        }
        with patch("app.integrations.updates.checker._fetch_json", return_value=release):
            result = update_checker.fetch_github_latest()

        self.assertEqual(result, "v1.2.0")

    def test_check_for_updates_uses_mocked_latest_data(self):
        latest = "v1.2.0"
        with patch("app.integrations.updates.checker._fetch_json", return_value={"tag_name": latest}):
            result = update_checker.check_for_installable_updates(current_version="v1.1.0")

        self.assertEqual(result["comparison"], -1)
        self.assertEqual(result["latest_version"], "v1.2.0")
        self.assertFalse(result["installer_available"])

    def test_tag_fallback_does_not_offer_installer(self):
        missing_release = HTTPError(update_checker.RELEASES_LATEST_API, 404, "Not Found", {}, None)
        tags = [{"name": "v1.3.0-rc.1"}, {"name": "v1.2.0"}]
        with patch.object(update_checker, "_fetch_json", side_effect=[missing_release, tags]):
            result = update_checker.check_for_installable_updates(current_version="v1.1.0")

        self.assertEqual(result["latest_version"], "v1.2.0")
        self.assertEqual(result["comparison"], -1)
        self.assertFalse(result["installer_available"])

    def test_github_rate_limit_is_reported_without_requesting_tags(self):
        rate_limit = HTTPError(update_checker.RELEASES_LATEST_API, 429, "Too Many Requests", {}, None)
        with patch.object(update_checker, "_fetch_json", side_effect=rate_limit) as fetch:
            with self.assertRaises(HTTPError):
                update_checker.check_for_updates()
        fetch.assert_called_once()


if __name__ == "__main__":
    unittest.main()
