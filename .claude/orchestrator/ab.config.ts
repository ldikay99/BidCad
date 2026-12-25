import base from "./playwright.config.ts";
export default { ...base, webServer: undefined, outputDir: process.env.AB_OUT, use: { ...base.use, baseURL: process.env.AB_URL } };
