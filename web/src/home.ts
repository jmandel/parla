// The start page. Links to samples used to open here, when the app had this address.
if (/^#sample=[\w-]+$/.test(location.hash)) location.replace(`./app.html${location.hash}`);
