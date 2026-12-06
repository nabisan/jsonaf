// Reference outputs from JSON.stringify for tests/golden.rs.
const fs = require("fs");
const dir = __dirname;
const values = fs.readFileSync(`${dir}/values.json`, "utf8").split("\n").filter((l) => l);
fs.writeFileSync(`${dir}/values.hum.json`,
  JSON.stringify(values.map((l) => JSON.stringify(JSON.parse(l), null, 2)), null, 1) + "\n");
const view = new DataView(new ArrayBuffer(8));
const floats = fs.readFileSync(`${dir}/floats.in`, "utf8").split("\n").filter((l) => l).map((hex) => {
  view.setBigUint64(0, BigInt(`0x${hex}`));
  return `${hex} ${JSON.stringify(view.getFloat64(0))}`;
});
fs.writeFileSync(`${dir}/floats.txt`, floats.join("\n") + "\n");
fs.unlinkSync(`${dir}/floats.in`);
