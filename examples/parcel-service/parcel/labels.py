from .validation import valid_postcode


def shipping_label(name, address, city, code, country, note=""):
    if not valid_postcode(code):
        raise ValueError("missing postal code")
    fields = [name, address, f"{city} {code}", country.upper()]
    if note:
        fields.append(note)
    return "\n".join(fields)
