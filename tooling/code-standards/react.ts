// Shared React rule: components are function declarations; other functions may stay arrow functions.
// Synced from itslucadev/home; edit it there.
// Usage: list it after Ultracite's react preset, which turns `react/function-component-definition` off:
//   extends: [standards, react, next, reactStandards]
import { defineConfig } from "oxlint";

export default defineConfig({
  overrides: [
    {
      files: ["**/*.tsx"],
      rules: {
        "eslint/func-style": ["error", "declaration", { allowArrowFunctions: true }],
        "react/function-component-definition": [
          "error",
          { namedComponents: "function-declaration", unnamedComponents: "arrow-function" },
        ],
      },
    },
  ],
});
