//! std/temporal dates are native Calendar.ISO dates, independent of time zones.
use super::Generator;

const NEW: &str = r#"defp temper_date(year, month, day) do
  case Elixir.Date.new(year, month, day) do
    {:ok, date} -> date
    {:error, _} -> throw(:temper_bubble)
  end
end"#;

// Date.from_iso8601/1 only accepts four digits. Temper fixes the last
// two fields at two code points and parses all three as signed Int32.
const PARSE: &str = r#"defp temper_date_parse(text) do
  case Elixir.Regex.run(~r/\A(.{4,})-(..)-(..)\z/us, text, capture: :all_but_first) do
    [year, month, day] ->
      temper_date(temper_parse_integer(year, 10, 2147483648),
                  temper_parse_integer(month, 10, 2147483648),
                  temper_parse_integer(day, 10, 2147483648))
    _ -> throw(:temper_bubble)
  end
end"#;

const YEARS: &str = r#"defp temper_date_years(first, last) do
  incomplete = {last.month, last.day} < {first.month, first.day}
  temper_wrap(last.year - first.year - if(incomplete, do: 1, else: 0), 32)
end"#;

// The stdlib computes (year - 1) in Int32 before calculating January 1.
// At Int32.min that wraps to Int32.max and shifts the weekday by one.
const WEEKDAY: &str = r#"defp temper_date_weekday(%Elixir.Date{year: -2147483648} = date),
  do: rem(Elixir.Date.day_of_week(date), 7) + 1
defp temper_date_weekday(date), do: Elixir.Date.day_of_week(date)"#;

impl Generator<'_> {
    pub(super) fn date_new(&self) {
        self.helpers.borrow_mut().insert(NEW);
    }

    pub(super) fn date_parse(&self) {
        self.helpers
            .borrow_mut()
            .extend([NEW, PARSE, include_str!("parse_integer.ex").trim_end()]);
    }

    pub(super) fn date_years(&self) {
        self.needs_wrap.set(true);
        self.helpers.borrow_mut().insert(YEARS);
    }

    pub(super) fn date_weekday(&self) {
        self.helpers.borrow_mut().insert(WEEKDAY);
    }
}
