using System.IO;
using System.Linq;
using SoulsFormats;

static class StepTiming
{
    const float OriginalEnd = 44f / 60f;
    const float ShortEnd = OriginalEnd * 2f / 3f;

    // All three dodge channels share one window. Only the end moves.
    public static void SetWindow(TAE.Animation step, bool original = false)
    {
        var events = step.Events.Where(e => e.Type == 954).ToArray();
        if (step.ID is not (213305 or 213306)
            || !events.Select(e => e.GetParameterBytes(false)[0]).Order().SequenceEqual(new byte[] { 2, 6, 7 })
            || events.Any(e => e.StartTime != 0 || e.EndTime != (original ? ShortEnd : OriginalEnd)))
            throw new InvalidDataException($"Unexpected sidestep dodge window {step.ID}");
        foreach (var e in events)
            e.EndTime = original ? OriginalEnd : ShortEnd;
    }
}
