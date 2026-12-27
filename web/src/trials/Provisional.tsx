// Says once that the orders in use are only recommended.
import { Button } from "../ui/controls";
import { acceptOrders, showVowel, undecided, useSettings, useTrials } from "./session";

/** `vowel`: only this one matters here. */
export function Provisional({ vowel }: { vowel?: string }) {
  const settings = useSettings();
  const suggestions = useTrials((s) => s.suggestions);
  const all = useTrials((s) => undecided(s).join("\n"));
  const open = all.split("\n").filter((v) => v && (!vowel || v === vowel));
  if (!open.length) return null;
  const recommended = open.every((v) => suggestions[v]?.nlpc === settings.vowels[v]!.nlpc);
  const many = open.length > 1;
  return (
    <div className="provisional">
      <span className="text">
        With the {recommended ? "recommended " : ""}order{many ? "s" : ""} {open.map((v) => (many ? `${v} ${settings.vowels[v]!.nlpc}` : settings.vowels[v]!.nlpc)).join(", ")}; not accepted yet.
      </span>
      <Button label={many ? "Accept orders" : "Accept order"} name={`Accept LPC order for ${open.join(", ")}`} onClick={() => acceptOrders(open)} />
      <Button label="Compare" name="Compare LPC orders" onClick={() => showVowel(open[0]!)} />
    </div>
  );
}
