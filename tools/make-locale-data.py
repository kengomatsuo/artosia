"""Writes what the program needs of Unicode CLDR besides the names of languages.

    python -I tools/make-locale-data.py <node_modules folder>

The folder holds cldr-core, cldr-dates-full and cldr-numbers-full at 49.0.0
(`bun add --ignore-scripts cldr-core@49.0.0 cldr-dates-full@49.0.0 cldr-numbers-full@49.0.0`).

crates/artosia-core/assets/locale.json, read by `crates/artosia-core/src/cldr.rs`:

  {"cldr": "49.0.0",
   "short": {"en": {"months": [12, January first], "days": [7, Sunday first]}, ...},
   "currencies": [{"code": "IDR", "symbol": "Rp", "decimals": 0, "after": false, "space": true,
                   "group": ".", "decimal": ",", "lakh": false}, ...],
   "countries": {"ID": {"currency": "IDR", "month_first": false}, ...}}

A currency is written as the country it belongs to writes it: `after` puts the symbol behind the
figure, `lakh` groups by two above the thousands, as India does. A symbol in a script that runs from
the right, or one that cannot be seen, gives way to the currency's code.

crates/artosia-office/assets/months.txt, read by `crates/artosia-office/src/birthdays.rs`: twelve
lines, January first, each month's full and short names in the ten languages, in small letters.
"""
import json
import os
import re
import sys
import unicodedata

TAG = "49.0.0"
LOCALES = {"en": "en", "id": "id", "zh-Hans": "zh-Hans", "zh-Hant": "zh-Hant", "ko": "ko", "ja": "ja", "es": "es", "pt-BR": "pt", "fr": "fr", "vi": "vi"}
# Whose way of writing a currency that several countries share is taken.
HOMES = {"EUR": "DE", "USD": "US", "GBP": "GB", "AUD": "AU", "NZD": "NZ", "CHF": "CH", "DKK": "DK", "NOK": "NO", "ILS": "IL", "MAD": "MA", "ZAR": "ZA", "XOF": "CI", "XAF": "CM", "XCD": "LC", "XPF": "PF"}
# CLDR gives the rupiah two decimals, which no church writes and no library made before the setting has.
WHOLE = {"IDR"}
DAYS = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"]


def read(*path):
    with open(os.path.join(*path), encoding="utf-8") as f:
        return json.load(f)


def main():
    folder = sys.argv[1]
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    numbers = os.path.join(folder, "cldr-numbers-full", "main")
    dates = os.path.join(folder, "cldr-dates-full", "main")
    supplemental = os.path.join(folder, "cldr-core", "supplemental")

    def calendar(locale):
        return read(dates, locale, "ca-gregorian.json")["main"][locale]["dates"]["calendars"]["gregorian"]

    short, months = {}, [set() for _ in range(12)]
    for window, locale in LOCALES.items():
        gregorian = calendar(locale)
        abbreviated = gregorian["months"]["format"]["abbreviated"]
        short[window] = {"months": [abbreviated[str(at)] for at in range(1, 13)], "days": [gregorian["days"]["format"]["abbreviated"][day] for day in DAYS]}
        for at in range(12):
            for name in (gregorian["months"]["format"]["wide"][str(at + 1)], gregorian["months"]["stand-alone"]["wide"][str(at + 1)], abbreviated[str(at + 1)]):
                # "1月" and "tháng 1" are numbers with a word, which the reader takes apart itself.
                if not re.search(r"\d", name):
                    months[at].add(name.lower().rstrip("."))

    likely = read(supplemental, "likelySubtags.json")["supplemental"]["likelySubtags"]
    regions = read(supplemental, "currencyData.json")["supplemental"]["currencyData"]
    known = read(root, "crates", "artosia-core", "assets", "countries.json")["languages"]

    def locale_of(country):
        parts = likely.get("und-" + country, "en-Latn-US").split("-")
        for name in ("-".join([parts[0], country]), "-".join(parts[:2] + [country]), "-".join(parts[:2]), parts[0]):
            if os.path.isdir(os.path.join(numbers, name)):
                return name
        return "en"

    countries, users = {}, {}
    for country in sorted(known):
        code = None
        for entry in regions["region"].get(country, []):
            for name, span in entry.items():
                if "_to" not in span and span.get("_tender") != "false":
                    code = code or name
        if code is None:
            continue
        pattern = calendar(locale_of(country))["dateFormats"]["short"]
        pattern = pattern if isinstance(pattern, str) else pattern["_value"]
        letters = [letter for letter in re.sub(r"[^dMy]", "", pattern)]
        countries[country] = {"currency": code, "month_first": letters.index("M") < letters.index("d") and letters[0] == "M"}
        users.setdefault(code, []).append(country)

    currencies = []
    for code in sorted(users):
        home = HOMES.get(code) or users[code][0]
        locale = locale_of(home)
        figures = read(numbers, locale, "numbers.json")["main"][locale]["numbers"]
        entry = read(numbers, locale, "currencies.json")["main"][locale]["numbers"]["currencies"].get(code, {})
        symbol = entry.get("symbol", code)
        if symbol == code:
            symbol = entry.get("symbol-alt-narrow", code)
        symbol = "".join(c for c in unicodedata.normalize("NFKC", symbol) if unicodedata.category(c) != "Cf")
        if not symbol or any(unicodedata.bidirectional(c) in ("R", "AL") for c in symbol):
            symbol = code
        marks = figures.get("symbols-numberSystem-latn") or read(numbers, "en", "numbers.json")["main"]["en"]["numbers"]["symbols-numberSystem-latn"]
        pattern = figures.get("currencyFormats-numberSystem-latn", {}).get("standard", "\u00a4#,##0.00").split(";")[0]
        pattern = "".join(c for c in pattern if unicodedata.category(c) != "Cf")
        after = pattern.index("\u00a4") > pattern.index("0")
        # A symbol that ends in a letter never touches the figure (CLDR's currencySpacing).
        touching = symbol[0] if after else symbol[-1]
        fractions = regions["fractions"]
        currencies.append({
            "code": code,
            "symbol": symbol,
            "decimals": 0 if code in WHOLE else int(fractions.get(code, fractions["DEFAULT"])["_digits"]),
            "after": after,
            "space": bool(re.search(r"\s", pattern)) or touching.isalpha(),
            "group": marks.get("currencyGroup", marks["group"]).replace("\u202f", "\u00a0"),
            "decimal": marks.get("currencyDecimal", marks["decimal"]),
            "lakh": "#,##,##0" in pattern,
        })

    out = os.path.join(root, "crates", "artosia-core", "assets", "locale.json")
    with open(out, "w", encoding="utf-8", newline="\n") as f:
        json.dump({"cldr": TAG, "short": short, "currencies": currencies, "countries": countries}, f, ensure_ascii=False, separators=(",", ":"), sort_keys=True)
        f.write("\n")
    words = os.path.join(root, "crates", "artosia-office", "assets", "months.txt")
    os.makedirs(os.path.dirname(words), exist_ok=True)
    with open(words, "w", encoding="utf-8", newline="\n") as f:
        f.writelines(" ".join(sorted(names)) + "\n" for names in months)
    print("%d currencies, %d countries, %d bytes" % (len(currencies), len(countries), os.path.getsize(out)))


main()
