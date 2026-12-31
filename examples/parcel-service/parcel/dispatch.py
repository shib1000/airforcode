from .routing import choose_carrier


def dispatch(parcel, carriers):
    return choose_carrier(
        carriers, parcel["zone"], parcel["weight"], parcel["fragile"],
        parcel["priority"], "manual review"
    )
