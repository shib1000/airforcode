# Parcel service exercise

This small Python example deliberately includes hard-to-change functions, a file writer and gaps in the tests. All data is synthetic. Run `python3 -m unittest discover -s tests` from this directory. Start with the routing rules, which select the first eligible carrier and otherwise return a fallback.

A suggested first change is to isolate the eligibility checks. Preserve candidate order, fallback behavior and the weight limit. Add a test for a candidate with multiple zones before making the change.
