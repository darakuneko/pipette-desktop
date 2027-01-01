# Time zone data for the time zone tests

TZif files for `Asia/Tokyo`, `America/New_York`, `America/Santiago` and
`America/Havana`, built from the IANA tz database release **2026e**.

The golden files of the time zone tests were recorded with this data. Later
releases change the rules of some of these zones (2026f keeps Cuba on -04
past 2026-11-01), so the tests must not read the host's tz database:
`in_each_time_zone` (`src/test_util.rs`) runs each zone other than `UTC`
with `TZ` set to the absolute path of the file here.

Built from `tzdata2026e.tar.gz` with:

```sh
zic -b fat -d <out> asia northamerica southamerica
```

then copying only the four files above, keeping their `Area/City` paths.

The directory holding the `Area/City` paths must not be named `zoneinfo`:
jiff reads the part of `TZ` after the last `zoneinfo/` as a zone name and,
when the host's database has that zone, uses it instead of the file.
