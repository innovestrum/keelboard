"use strict";

// The words of the page in the owner's language, and those that keelboard shows in the frame of a template
// (src/language.rs). A gap such as `{title}` stands in the words, never a piece of a sentence beside them, because
// another language has another order. An ask's own text is never looked up here.

/** `words` has a text for each name, or one for each plural form, which goes by the value `n`. */
function speaker(language, words) {
  const plural = new Intl.PluralRules(language);
  const said = (name, { n }) => {
    const text = words[name];
    if (text === undefined) throw new Error(`no words for ${name}`);
    return typeof text === "string" ? text : (text[plural.select(n)] ?? text.other);
  };
  return {
    t: (name, values = {}) => said(name, values).replace(/\{(\w+)\}/g, (_, gap) => values[gap]),
    /** The same with elements in the gaps, as `append` takes them. */
    tParts: (name, values) => said(name, values).split(/\{(\w+)\}/).map((part, at) => (at % 2 ? values[part] : part)).flat().filter((part) => part !== ""),
  };
}
