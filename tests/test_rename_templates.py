import unittest
from datetime import date

from PIL import Image

import app.domain.rename_templates as rt
from app.infrastructure.rename_metadata import rename_metadata


class RenameTemplateTests(unittest.TestCase):
    def test_date_rules_keep_the_single_separator(self):
        today = date(2026, 12, 3)
        for index, prefix in enumerate(("2026-12-03", "03-12-2026")):
            with self.subTest(index=index):
                self.assertEqual(
                    rt.render_standard_name("Дата в начале названия", "report.pdf", {"date_format": index}, 0, today),
                    f"{prefix}_report.pdf",
                )
                self.assertEqual(
                    rt.render_standard_name(
                        "Нумерация с датой", "report.pdf",
                        {"date_format": index, "start": 1, "step": 1, "digits": 3}, 0, today,
                    ),
                    f"{prefix}_001.pdf",
                )

    def test_regex_replace_supports_groups_and_ignore_case(self):
        self.assertEqual(
            rt.regex_replace("IMG_0042", r"^img_(\d+)$", r"Фото_\1", ignore_case=True),
            "Фото_0042",
        )

    def test_case_modes(self):
        self.assertEqual(rt.apply_case_mode("my FILE", "lower"), "my file")
        self.assertEqual(rt.apply_case_mode("my FILE", "upper"), "MY FILE")
        self.assertEqual(rt.apply_case_mode("my FILE", "title"), "My File")
        self.assertEqual(rt.apply_case_mode("my FILE", "sentence"), "My file")
        self.assertEqual(rt.apply_case_mode("my FILE", "swap"), "MY file")

    def test_sentence_case_skips_symbols_before_the_first_letter(self):
        self.assertEqual(rt.apply_case_mode("__01_ёЛКА и ДОГОВОР", "sentence"), "__01_Ёлка и договор")
        self.assertEqual(rt.apply_case_mode("__01_+-", "sentence"), "__01_+-")

    def test_get_date_format_known(self):
        self.assertEqual(rt.get_date_format("ГГГГММДД (20240115)"), "%Y%m%d")

    def test_get_date_format_default(self):
        self.assertEqual(rt.get_date_format("UNKNOWN"), "%Y-%m-%d")

    def test_custom_template_keeps_extension_and_does_not_expand_original_name(self):
        template = rt.parse_custom_template("снимок_{num:04d,start=10,step=2}_{name}.{ext}")
        self.assertEqual((template.start, template.step), (10, 2))
        self.assertEqual(template.render("img{date}", ".jpg", 10, "2026-12-01", {}), "снимок_0010_img{date}.jpg")
        self.assertEqual(rt.parse_custom_template("{name}").render("a.jpg", ".jpg", 1, "", {}), "a.jpg.jpg")

    def test_custom_template_rejects_bad_fields_and_unbounded_width(self):
        for pattern in ("{неизвестно}", "{name", "{num:999999999d}", "{num:step=0}", "{name:bad}", "{size:compact}"):
            with self.subTest(pattern=pattern), self.assertRaises(ValueError):
                rt.parse_custom_template(pattern)


def test_custom_template_reads_exif_and_image_dimensions(tmp_path):
    photo = tmp_path / "photo.jpg"
    exif = Image.Exif()
    exif[36867] = "2024:02:03 10:20:30"
    Image.new("RGB", (16, 9)).save(photo, exif=exif)
    template = rt.parse_custom_template("{exif_date:compact}_{width}x{height}_{name}")
    metadata = rename_metadata(str(photo), template.metadata_fields, is_file=True)
    assert template.render("photo", ".jpg", 1, "", metadata) == "20240203_16x9_photo.jpg"


def test_custom_template_uses_file_context_and_formats_fields(tmp_path):
    folder = tmp_path / "Archive"
    folder.mkdir()
    file = folder / "First RECORD.txt"
    file.write_bytes(b"sample")
    template = rt.parse_custom_template("{parent}_{size}_{date:dmy}_{num:1d}_{name:lower}_{name:upper}_{name:title}")
    metadata = rename_metadata(str(file), template.metadata_fields, is_file=True)
    assert template.render(file.stem, file.suffix, 2, "2026-12-01", metadata) == (
        "Archive_6_01-12-2026_2_first record_FIRST RECORD_First Record.txt"
    )
    assert rename_metadata(str(folder), template.metadata_fields, is_file=False) == {"parent": tmp_path.name}
    assert rt.parse_custom_template("{name}{exif_date:compact}").render("note", ".txt", 1, "", {}) == "note.txt"


if __name__ == "__main__":
    unittest.main()
