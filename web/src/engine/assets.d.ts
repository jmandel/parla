// Files that the bundler copies; the import is their address.
declare module "*.wasm" {
  const url: string;
  export default url;
}
declare module "*/worker.bundle.js" {
  const url: string;
  export default url;
}
declare module "*.gz" {
  const url: string;
  export default url;
}
