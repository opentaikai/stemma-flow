#!/usr/bin/env python3
"""Generate machine-translation drafts for a locale catalog with Bing.

This is a development tool, not part of the application build. It requires the
``translators`` package:

    pip install translators

Drafts are written to ``locales/drafts/<code>.toml`` and are never embedded by
``build.rs``. A native reviewer must inspect the draft and promote it with
``scripts/i18n_promote.py``.

Example:
    python3 scripts/i18n_mt_bing.py es
"""

from __future__ import annotations

import argparse
import json
import signal
import sys
import time
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LOCALES = ROOT / "locales"
DRAFTS = LOCALES / "drafts"

LANGUAGE_NAMES = {
    "es": "Español",
    "fr": "Français",
    "it": "Italiano",
    "ru": "Русский",
    "zh-Hans": "简体中文",
}

# Exact source strings that must use one consistent glossary term. Longer
# sentences are left to the translation engine.
GLOSSARY = {
    "es": {
        "People": "Personas",
        "Places": "Lugares",
        "Events": "Eventos",
        "Families": "Familias",
        "Sources": "Fuentes",
        "Repositories": "Repositorios",
        "Media": "Medios",
        "Notes": "Notas",
        "Tasks": "Tareas",
        "Groups": "Grupos",
        "Person": "Persona",
        "Family": "Familia",
        "Place": "Lugar",
        "Event": "Evento",
        "Citation": "Cita",
        "Citations": "Citas",
        "Tree": "Árbol",
        "Living": "Vivo",
        "Private": "Privado",
        "Root": "Raíz",
        "Filter:": "Filtrar:",
        "Done": "Listo",
    },
    "fr": {
        "People": "Personnes",
        "Places": "Lieux",
        "Events": "Événements",
        "Families": "Familles",
        "Sources": "Sources",
        "Repositories": "Dépôts",
        "Media": "Médias",
        "Notes": "Notes",
        "Tasks": "Tâches",
        "Groups": "Groupes",
        "Person": "Personne",
        "Family": "Famille",
        "Place": "Lieu",
        "Event": "Événement",
        "Citation": "Citation",
        "Citations": "Citations",
        "Tree": "Arbre",
        "Living": "Vivant",
        "Private": "Privé",
        "Root": "Racine",
        "Filter:": "Filtrer :",
        "Done": "Terminé",
    },
    "it": {
        "People": "Persone",
        "Places": "Luoghi",
        "Events": "Eventi",
        "Families": "Famiglie",
        "Sources": "Fonti",
        "Repositories": "Archivi",
        "Media": "Media",
        "Notes": "Note",
        "Tasks": "Attività",
        "Groups": "Gruppi",
        "Person": "Persona",
        "Family": "Famiglia",
        "Place": "Luogo",
        "Event": "Evento",
        "Citation": "Citazione",
        "Citations": "Citazioni",
        "Tree": "Albero",
        "Living": "Vivente",
        "Private": "Privato",
        "Root": "Radice",
        "Filter:": "Filtro:",
        "Done": "Fatto",
    },
    "ru": {
        "People": "Люди",
        "Places": "Места",
        "Events": "События",
        "Families": "Семьи",
        "Sources": "Источники",
        "Repositories": "Хранилища",
        "Media": "Медиа",
        "Notes": "Заметки",
        "Tasks": "Задачи",
        "Groups": "Группы",
        "Person": "Человек",
        "Family": "Семья",
        "Place": "Место",
        "Event": "Событие",
        "Citation": "Цитата",
        "Citations": "Цитаты",
        "Tree": "Дерево",
        "Living": "Живой",
        "Private": "Приватный",
        "Root": "Корень",
        "Filter:": "Фильтр:",
        "Done": "Готово",
    },
    "zh-Hans": {
        "People": "人物",
        "Places": "地点",
        "Events": "事件",
        "Families": "家庭",
        "Sources": "来源",
        "Repositories": "资料库",
        "Media": "媒体",
        "Notes": "笔记",
        "Tasks": "任务",
        "Groups": "群组",
        "Person": "人物",
        "Family": "家庭",
        "Place": "地点",
        "Event": "事件",
        "Citation": "引用",
        "Citations": "引用",
        "Tree": "家谱",
        "Living": "在世",
        "Private": "私密",
        "Root": "根节点",
        "Filter:": "筛选：",
        "Done": "完成",
    },
}

# Key-specific corrections for high-visibility navigation strings where the
# engine's literal translation is awkward.
KEY_OVERRIDES = {
    "es": {
        "tabs.graph": "Vista gráfica",
        "find.title": "Buscar en todas partes",
    },
    "fr": {
        "find.title": "Rechercher partout",
    },
    "it": {
        "tabs.graph": "Vista grafo",
        "find.title": "Cerca ovunque",
    },
    "ru": {
        "welcome.tagline": "Быстрое генеалогическое ПО с открытым исходным кодом, ориентированное на события",
    },
    "zh-Hans": {
        "people.add": "+ 添加独立人物",
        "people.empty": "还没有人物 — 使用上方按钮添加一个。",
        "welcome.tagline": "快速、开源、以事件为中心的家谱软件",
    },
}

# Russian needs separate few/many forms; copying the `other` form is
# grammatically wrong. These cover every plural group in en.toml.
RUSSIAN_PLURALS = {
    "media.links": {
        "one": "{count} ссылка",
        "few": "{count} ссылки",
        "many": "{count} ссылок",
        "other": "{count} ссылки",
    },
    "status.coordinates_updated": {
        "one": "Обновлены координаты для 1 места",
        "few": "Обновлены координаты для {count} мест",
        "many": "Обновлены координаты для {count} мест",
        "other": "Обновлены координаты для {count} мест",
    },
    "status.fields_replaced": {
        "one": "Заменено 1 поле",
        "few": "Заменено {count} поля",
        "many": "Заменено {count} полей",
        "other": "Заменено {count} поля",
    },
    "status.geocode_cache_cleared": {
        "one": "Очищен 1 кэшированный результат поиска места",
        "few": "Очищено {count} кэшированных результата поиска места",
        "many": "Очищено {count} кэшированных результатов поиска места",
        "other": "Очищено {count} кэшированных результатов поиска места",
    },
    "status.source_merged": {
        "one": "Объединена 1 цитата",
        "few": "Объединены {count} цитаты",
        "many": "Объединено {count} цитат",
        "other": "Объединено {count} цитат",
    },
    "status.backed_up_missing": {
        "one": "Медиафайлы ({media}) скопированы в {path}, отсутствует 1 медиафайл",
        "few": "Медиафайлы ({media}) скопированы в {path}, отсутствуют {missing} медиафайла",
        "many": "Медиафайлы ({media}) скопированы в {path}, отсутствует {missing} медиафайлов",
        "other": "Медиафайлы ({media}) скопированы в {path}, отсутствует {missing} медиафайлов",
    },
    "status.restored_missing": {
        "one": "Дерево восстановлено в {path}, отсутствует 1 медиафайл",
        "few": "Дерево восстановлено в {path}, отсутствуют {missing} медиафайла",
        "many": "Дерево восстановлено в {path}, отсутствует {missing} медиафайлов",
        "other": "Дерево восстановлено в {path}, отсутствует {missing} медиафайлов",
    },
    "sources.citations": {
        "one": "({count} цитата)",
        "few": "({count} цитаты)",
        "many": "({count} цитат)",
        "other": "({count} цитаты)",
    },
    "sources.merge_target_count": {
        "one": "{template}: {count} цитата",
        "few": "{template}: {count} цитаты",
        "many": "{template}: {count} цитат",
        "other": "{template}: {count} цитат",
    },
    "sources.merge_moving_count": {
        "one": "{template}: {count} цитата будет перемещена",
        "few": "{template}: {count} цитаты будут перемещены",
        "many": "{template}: {count} цитат будут перемещены",
        "other": "{template}: {count} цитат будут перемещены",
    },
    "places.events_lose_place": {
        "one": "1 событие потеряет своё место.",
        "few": "{count} события потеряют своё место.",
        "many": "{count} событий потеряют своё место.",
        "other": "{count} событий потеряют своё место.",
    },
    "places.events_use": {
        "one": "{count} событие использует это место",
        "few": "{count} события используют это место",
        "many": "{count} событий используют это место",
        "other": "{count} событий используют это место",
    },
    "places.used_by": {
        "one": "Используется в 1 событии",
        "few": "Используется в {count} событиях",
        "many": "Используется в {count} событиях",
        "other": "Используется в {count} событиях",
    },
    "citations.used_by": {
        "one": "используется в 1 факте",
        "few": "используется в {count} фактах",
        "many": "используется в {count} фактах",
        "other": "используется в {count} фактах",
    },
    "repositories.source_links_removed": {
        "one": "Будет удалена 1 ссылка на источник.",
        "few": "Будут удалены {count} ссылки на источник.",
        "many": "Будет удалено {count} ссылок на источник.",
        "other": "Будет удалено {count} ссылок на источник.",
    },
    "media_repair.missing": {
        "one": "Отсутствует {count} медиафайл.",
        "few": "Отсутствуют {count} медиафайла.",
        "many": "Отсутствует {count} медиафайлов.",
        "other": "Отсутствует {count} медиафайлов.",
    },
    "kinship_report.count": {
        "one": "{count} человек",
        "few": "{count} человека",
        "many": "{count} человек",
        "other": "{count} человека",
    },
    "tasks.links": {
        "one": "{count} ссылка",
        "few": "{count} ссылки",
        "many": "{count} ссылок",
        "other": "{count} ссылки",
    },
    "geocode.lookup": {
        "one": "Найти {count} место",
        "few": "Найти {count} места",
        "many": "Найти {count} мест",
        "other": "Найти {count} мест",
    },
}

PLURAL_SUFFIXES = ("_one", "_few", "_many", "_other")


def flatten(prefix: str, value: object, out: dict[str, str]) -> None:
    if not isinstance(value, dict):
        return
    for key, child in value.items():
        path = f"{prefix}.{key}" if prefix else key
        if isinstance(child, dict):
            flatten(path, child, out)
        elif isinstance(child, str):
            out[path] = child
        else:
            out[path] = str(child)


def placeholders(text: str) -> list[str]:
    import re

    return sorted(re.findall(r"\{[^{}]+\}", text))


def preserve_edges(source: str, translated: str) -> str:
    if source.startswith("+") and not translated.startswith("+"):
        translated = "+ " + translated.lstrip()
    if source.endswith("…"):
        translated = translated.rstrip(".")
        if not translated.endswith("…"):
            translated += "…"
    if source[:1].isspace() and not translated[:1].isspace():
        translated = source[0] + translated
    if source[-1:].isspace() and not translated[-1:].isspace():
        translated = translated + source[-1]
    return translated


def request(engine, text: str, code: str, timeout: int = 45) -> str:
    def expire(_signum, _frame):
        raise TimeoutError("translation request timed out")

    previous = signal.signal(signal.SIGALRM, expire)
    signal.alarm(timeout)
    try:
        return engine.translate_text(
            text, translator="bing", from_language="en", to_language=code
        )
    finally:
        signal.alarm(0)
        signal.signal(signal.SIGALRM, previous)


def translate_batch(engine, texts: list[str], code: str) -> list[str]:
    joined = "\n".join(texts)
    for attempt in range(3):
        try:
            output = request(engine, joined, code)
            lines = output.split("\n")
            if len(lines) == len(texts):
                return lines
        except Exception:  # noqa: BLE001 - retry translator transport failures
            time.sleep(2 * (attempt + 1))
            continue
        time.sleep(2 * (attempt + 1))
    results = []
    for text in texts:
        translated = text
        for attempt in range(3):
            try:
                translated = request(engine, text, code)
                break
            except Exception:  # noqa: BLE001 - retry translator transport failures
                time.sleep(2 * (attempt + 1))
        results.append(translated)
    return results


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("code", choices=sorted(LANGUAGE_NAMES))
    parser.add_argument("--batch-size", type=int, default=30)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()

    try:
        import translators as ts
    except ImportError:
        print(
            "translators is not installed; run: pip install translators",
            file=sys.stderr,
        )
        return 1

    with (LOCALES / "en.toml").open("rb") as handle:
        english = tomllib.load(handle)
    flat: dict[str, str] = {}
    flatten("", english, flat)

    glossary = GLOSSARY[args.code]
    source = {
        key: value
        for key, value in flat.items()
        if key not in {"language.code", "language.name"}
    }

    unique = []
    for value in dict.fromkeys(source.values()):
        if not any(char.isalpha() for char in value):
            continue
        if value in glossary:
            continue
        unique.append(value)

    translated_values: dict[str, str] = {}
    for start in range(0, len(unique), args.batch_size):
        batch = unique[start : start + args.batch_size]
        results = translate_batch(ts, batch, args.code)
        for original, translated in zip(batch, results):
            translated = translated.strip()
            if placeholders(original) != placeholders(translated):
                translated = original
            translated_values[original] = preserve_edges(original, translated)
        print(
            f"{args.code}: {min(start + len(batch), len(unique))}/{len(unique)}",
            flush=True,
        )

    translated: dict[str, str] = {}
    overrides = KEY_OVERRIDES[args.code]
    for key, value in source.items():
        translated[key] = overrides.get(
            key, glossary.get(value, translated_values.get(value, value))
        )

    if args.code == "ru":
        for base, forms in RUSSIAN_PLURALS.items():
            for category, text in forms.items():
                translated[f"{base}_{category}"] = text
    elif args.code == "it":
        for key in list(translated):
            if key.endswith("_other"):
                translated[key[: -len("_other")] + "_many"] = translated[key]
    elif args.code == "zh-Hans":
        for key in list(translated):
            if key.endswith("_one"):
                del translated[key]
            elif key.endswith("_other"):
                # Chinese has no plural distinction; the `other` form is used.
                pass

    output = args.output or DRAFTS / f"{args.code}.toml"
    output.parent.mkdir(parents=True, exist_ok=True)
    lines = [
        f"language.code = {json.dumps(args.code, ensure_ascii=False)}",
        f"language.name = {json.dumps(LANGUAGE_NAMES[args.code], ensure_ascii=False)}",
        "",
    ]
    for key, value in translated.items():
        lines.append(f"{key} = {json.dumps(value, ensure_ascii=False)}")
    output.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"wrote {output} ({len(translated)} keys)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
