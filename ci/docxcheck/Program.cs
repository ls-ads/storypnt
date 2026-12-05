// Checks each DOCX named on the command line against Word's schema, with
// the validator in Microsoft's Open XML SDK, and prints every fault found.
// CI runs it on the manuscripts storypnt's tests write (OUT-003), as it
// runs epubcheck on the ebooks. It is never shipped.

using DocumentFormat.OpenXml;
using DocumentFormat.OpenXml.Packaging;
using DocumentFormat.OpenXml.Validation;

if (args.Length == 0)
{
    Console.Error.WriteLine("usage: docxcheck FILE.docx...");
    return 2;
}

var validator = new OpenXmlValidator(FileFormatVersions.Office2019);
var faults = 0;
foreach (var path in args)
{
    try
    {
        using var document = WordprocessingDocument.Open(path, false);
        var errors = validator.Validate(document).ToList();
        Console.WriteLine($"== {path}: {errors.Count} faults");
        foreach (var error in errors)
        {
            Console.WriteLine($"  {error.Part?.Uri} {error.Path?.XPath}: {error.Description}");
        }
        faults += errors.Count;
    }
    catch (Exception error)
    {
        // A file the SDK cannot open at all is a fault too.
        Console.WriteLine($"== {path}: cannot be read: {error.Message}");
        faults += 1;
    }
}
return faults == 0 ? 0 : 1;
