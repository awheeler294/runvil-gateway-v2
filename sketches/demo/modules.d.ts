// The build's made-up modules (build.ts): the Gateway's API description,
// its settings schema and the page's icons, inlined into the demo file.

declare module "demo:openapi" {
  const value: unknown;
  export default value;
}

declare module "demo:schema" {
  const value: unknown;
  export default value;
}

declare module "demo:images" {
  const value: Readonly<Record<string, string>>;
  export default value;
}
