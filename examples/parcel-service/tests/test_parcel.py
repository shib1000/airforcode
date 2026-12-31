import unittest

from parcel.pricing import quote
from parcel.routing import choose_carrier
from parcel.tracking import latest_status
from parcel.validation import valid_postcode
from parcel.weights import billable_weight


class ParcelTests(unittest.TestCase):
    def test_exact_limit_and_order(self):
        base = dict(active=True, zones=["east"], limit=1000)
        carriers = [dict(base, name="a"), dict(base, name="b")]
        self.assertEqual(choose_carrier(carriers, "east", 1000, False, False, "?"), "a")

    def test_priority_fallback(self):
        carrier = dict(active=True, zones=["east"], limit=1000, name="a", express=False)
        self.assertEqual(choose_carrier([carrier], "east", 30, False, True, "?"), "?")

    def test_base_price(self):
        self.assertEqual(quote(500, 1, 1, 1, False, False, False), 350)

    def test_volume(self):
        self.assertEqual(billable_weight(5, 8, 4, 4), 26)

    def test_blank_postcode(self):
        self.assertFalse(valid_postcode("   "))

    def test_latest_status(self):
        events = [dict(time=4, status="delivered"), dict(time=1, status="new")]
        self.assertEqual(latest_status(events), "delivered")
