package orders

import "testing"

func TestDelivered(t *testing.T) {
	order := Order{ID: "101", Status: "delivered"}
	if !order.Delivered() {
		t.Fatal("expected a delivered order")
	}
}
