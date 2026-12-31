from unittest import TestCase

from audit import delivered


class AuditTest(TestCase):
    def test_total(self):
        orders = [{"status": "pending"}, {"status": "delivered"}]
        self.assertEqual(delivered(orders), 1)
